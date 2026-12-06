use super::*;

#[test]
fn immutable_history_and_file_authority_fences_reject_replacements() {
    let mut m = model();
    let snapshot = Arc::make_mut(m.git.snapshot.as_mut().unwrap());
    let commit = GitCommit {
        oid: "a".repeat(40),
        parents: vec![],
        author: "author".into(),
        committed_at: 0,
        subject: "subject".into(),
    };
    snapshot.value.log.push(commit.clone());
    let target = GitCommitTarget {
        workspace: snapshot.workspace.clone(),
        service: snapshot.service.clone(),
        repository: snapshot.repository.clone(),
        commit: commit.clone(),
        range_base: None,
    };
    let identity = HistoryIdentity(m.git.scope.clone().unwrap(), target.clone());
    assert!(history_available(&m.git, &identity));
    let file = GitCommitFile {
        path: GitPath::new(b"src/file.rs".to_vec()).unwrap(),
        original_path: None,
        change: GitChange::Modified,
        old_mode: "100644".into(),
        new_mode: "100644".into(),
        old_oid: "b".repeat(40),
        new_oid: "c".repeat(40),
    };
    m.git.target = Some(target);
    m.git.changes = Some(Arc::new(GitCommitChanges {
        commit,
        base: None,
        files: vec![file.clone()],
        parent_commits: Vec::new(),
        author_email: String::new(),
        body: String::new(),
        refs: Vec::new(),
        lines: Vec::new(),
    }));
    let file_identity = FileIdentity(identity.clone(), file);
    assert!(file_available(&m.git, &file_identity));
    m.git.loading = true;
    assert!(!history_available(&m.git, &identity));
    assert!(!file_available(&m.git, &file_identity));
    m.git.loading = false;
    Arc::make_mut(m.git.changes.as_mut().unwrap()).files.clear();
    assert!(!file_available(&m.git, &file_identity));
    Arc::make_mut(m.git.snapshot.as_mut().unwrap())
        .service
        .epoch += 1;
    assert!(!history_available(&m.git, &identity));
}

#[test]
fn direct_parent_authority_is_exact_and_limited_to_the_observed_comparison() {
    let mut m = model();
    let snapshot = m.git.snapshot.as_ref().unwrap();
    let parent = GitCommit {
        oid: "b".repeat(40),
        parents: vec![],
        author: "author".into(),
        committed_at: 0,
        subject: "parent".into(),
    };
    let child = GitCommit {
        oid: "a".repeat(40),
        parents: vec![parent.oid.clone()],
        subject: "child".into(),
        ..parent.clone()
    };
    let target = GitCommitTarget {
        workspace: snapshot.workspace.clone(),
        service: snapshot.service.clone(),
        repository: snapshot.repository.clone(),
        commit: child.clone(),
        range_base: None,
    };
    let mut candidate = GitCommitTarget {
        commit: parent.clone(),
        ..target.clone()
    };
    m.git.target = Some(target);
    assert!(!m.git.knows_commit(&candidate));
    m.git.changes = Some(Arc::new(GitCommitChanges {
        commit: child,
        base: Some(parent.oid.clone()),
        files: vec![],
        parent_commits: vec![parent.clone()],
        author_email: String::new(),
        body: String::new(),
        refs: vec![],
        lines: vec![],
    }));
    assert!(m.git.knows_commit(&candidate));
    candidate.commit.subject = "substituted".into();
    assert!(!m.git.knows_commit(&candidate));
    candidate.commit = parent;
    candidate.service.epoch += 1;
    assert!(!m.git.knows_commit(&candidate));
}

#[test]
fn byte_paths_remain_distinct_even_when_display_is_lossy() {
    let make = |byte| GitPathStatus {
        path: GitPath::new(vec![b's', b'/', byte]).unwrap(),
        original_path: None,
        index: GitChange::Unchanged,
        worktree: GitChange::Untracked,
        conflicted: false,
        submodule: None,
        index_lines: None,
        worktree_lines: None,
    };
    let rows = status::rows(&[make(0xff), make(0xfe)], status::Group::Unstaged);
    assert_eq!(rows.len(), 2);
    assert_eq!(
        status::path_parts(&rows[0].path),
        status::path_parts(&rows[1].path)
    );
    assert_ne!(rows[0].path.as_bytes(), rows[1].path.as_bytes());
}

#[test]
fn absence_is_a_pane_state_and_only_failures_interrupt_the_window() {
    let mut ui = Mounted::new();
    // A project folder without `.git` is ordinary: the pane explains it and the
    // window shows no error.
    ui.update(|| {
        MODEL.with(|slot| {
            slot.borrow().unwrap().update(|m| {
                m.git.snapshot = None;
                m.git.presence = GitPresence::Absent;
            })
        })
    });
    assert!(
        FEEDBACK.with(|slot| slot.borrow().is_empty()),
        "absence must not reach window feedback"
    );
    assert!(ui.has("This folder is not a Git repository"));
    assert!(!ui.has("Commit"));

    // A real failure keeps its detail, and only that interrupts the window.
    FEEDBACK.with(|slot| slot.borrow_mut().clear());
    ui.update(|| {
        MODEL.with(|slot| {
            slot.borrow().unwrap().update(|m| {
                m.git.snapshot = None;
                m.git.presence = GitPresence::Failed;
                m.git.diagnostic = Some("Workspace root is unavailable".into());
            })
        })
    });
    FEEDBACK.with(|slot| {
        assert!(
            slot.borrow()
                .contains(&octarium_i18n::message::UiText::verbatim(
                    "Workspace root is unavailable"
                ))
        )
    });
    ui.update(|| {
        let copy = COPY.with(|slot| slot.borrow().unwrap().read_only());
        assert!(
            presentation::diff_text(
                &GitDiffContent::TooLarge {
                    actual_bytes: 1024,
                    limit: 512
                },
                copy
            )
            .contains("512")
        );
        for content in [
            GitDiffContent::Binary {
                before_bytes: 1,
                after_bytes: 2,
            },
            GitDiffContent::UnsupportedEncoding,
            GitDiffContent::Submodule,
            GitDiffContent::MetadataOnly,
        ] {
            assert!(!presentation::diff_text(&content, copy).is_empty());
        }
        assert_eq!(
            presentation::diff_text(&GitDiffContent::Text("exact patch".into()), copy),
            "exact patch"
        );
    });
}

#[test]
fn reader_sliding_window_pages_both_older_and_newer_commits() {
    use std::sync::atomic::{AtomicU64, Ordering};

    use crate::{
        port::{GitCancel, GitCompletion, GitJob, GitService},
        reader::{GitReader, LOG_WINDOW_MAX},
    };

    struct PagedService {
        commits: Vec<GitCommit>,
        workspace: WorkspaceKey,
        service: ServiceId,
        repository: GitRepository,
        revision: AtomicU64,
    }
    struct PageJob {
        snapshot: GitObservation<GitSnapshot>,
    }
    impl GitJob for PageJob {
        fn cancellation(&self) -> GitCancel {
            Arc::new(|| {})
        }
        fn run(self: Box<Self>) -> GitCompletion {
            GitCompletion {
                mutation: None,
                observation: Ok(self.snapshot),
            }
        }
    }
    impl GitService for PagedService {
        fn prepare(&self, _: Option<GitMutation>) -> Box<dyn GitJob> {
            self.prepare_log_page(0, LOG_PAGE)
        }
        fn prepare_log_page(&self, skip: usize, log: usize) -> Box<dyn GitJob> {
            let revision = self.revision.fetch_add(1, Ordering::Relaxed) + 1;
            let end = (skip + log).min(self.commits.len());
            let page = if skip < self.commits.len() {
                self.commits[skip..end].to_vec()
            } else {
                Vec::new()
            };
            Box::new(PageJob {
                snapshot: GitObservation {
                    workspace: self.workspace.clone(),
                    service: self.service.clone(),
                    repository: self.repository.clone(),
                    revision,
                    observed_at: SystemTime::UNIX_EPOCH,
                    value: GitSnapshot {
                        status: GitStatus {
                            head: GitHead {
                                branch: Some("main".into()),
                                oid: Some(self.commits[0].oid.clone()),
                                ..Default::default()
                            },
                            ..Default::default()
                        },
                        log: page,
                        ..Default::default()
                    },
                },
            })
        }
    }

    let workspace = WorkspaceKey {
        backend: BackendId::parse("git-view").unwrap(),
        workspace: WorkspaceId::new(),
    };
    let repository = GitRepository {
        common_directory: "/repo/.git".into(),
        git_directory: "/repo/.git".into(),
        worktree_root: "/repo".into(),
        workspace_root: "/repo".into(),
    };
    let commits: Vec<GitCommit> = (0..550)
        .map(|i| GitCommit {
            oid: format!("{i:040x}"),
            parents: Vec::new(),
            author: "Ada".into(),
            committed_at: 0,
            subject: format!("commit {i}"),
        })
        .collect();
    let mut reader = GitReader::start().unwrap();
    let svc = Arc::new(PagedService {
        commits,
        workspace: workspace.clone(),
        service: ServiceId {
            backend: BackendId::parse("git-view").unwrap(),
            epoch: 1,
        },
        repository: repository.clone(),
        revision: AtomicU64::new(0),
    });
    let scope = GitScope {
        workspace,
        request: 1,
        incarnation: 1,
    };
    reader.attach(
        scope.clone(),
        svc.service.clone(),
        svc,
        repository.workspace_root,
    );
    let run = |reader: &mut GitReader, action: GitAction| {
        let generation = reader.view.generation;
        reader.submit(GitIntent {
            scope: scope.clone(),
            generation,
            action,
        });
        for _ in 0..200 {
            if reader.tick() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        panic!("GitReader job timed out");
    };

    run(&mut reader, GitAction::Observe);
    assert_eq!(reader.view.log_offset, 0);
    assert!(reader.view.log_has_older);
    assert_eq!(reader.view.snapshot.as_ref().unwrap().value.log.len(), 100);

    for next in [100, 200, 300, 400] {
        run(
            &mut reader,
            GitAction::Log(GitLogPage::Older {
                skip: next,
                count: LOG_PAGE,
            }),
        );
    }
    // Past LOG_WINDOW_MAX (400), the oldest-unused top page slides out.
    assert_eq!(reader.view.log_offset, 100);
    let log = &reader.view.snapshot.as_ref().unwrap().value.log;
    assert_eq!(log.len(), LOG_WINDOW_MAX);
    assert_eq!(log[0].subject, "commit 100");
    assert_eq!(log[399].subject, "commit 499");
    assert!(reader.view.log_has_older);

    // Final short page marks end of history.
    run(
        &mut reader,
        GitAction::Log(GitLogPage::Older {
            skip: 500,
            count: LOG_PAGE,
        }),
    );
    assert_eq!(reader.view.log_offset, 150);
    assert!(!reader.view.log_has_older);
    assert_eq!(
        reader
            .view
            .snapshot
            .as_ref()
            .unwrap()
            .value
            .log
            .last()
            .unwrap()
            .subject,
        "commit 549"
    );

    // Scrolling back toward the start reloads newer commits and restores older edge.
    run(
        &mut reader,
        GitAction::Log(GitLogPage::Newer {
            skip: 50,
            count: LOG_PAGE,
        }),
    );
    assert_eq!(reader.view.log_offset, 50);
    assert!(reader.view.log_has_older);
    assert_eq!(
        reader.view.snapshot.as_ref().unwrap().value.log[0].subject,
        "commit 50"
    );

    // Back to latest resets directly to HEAD (offset 0, newest 100).
    run(&mut reader, GitAction::Log(GitLogPage::Latest(LOG_PAGE)));
    assert_eq!(reader.view.log_offset, 0);
    assert!(reader.view.log_has_older);
    assert_eq!(reader.view.snapshot.as_ref().unwrap().value.log.len(), 100);
    assert_eq!(
        reader.view.snapshot.as_ref().unwrap().value.log[0].subject,
        "commit 0"
    );
}

#[test]
fn reader_repaints_a_revisited_project_from_its_warm_reads() {
    use std::sync::atomic::{AtomicU64, Ordering};

    use crate::{
        port::{GitJob, GitReadJob, GitService},
        reader::{GitReader, GitScope},
    };

    struct WarmService {
        workspace: WorkspaceKey,
        service: ServiceId,
        repository: GitRepository,
        revision: AtomicU64,
    }
    struct UnusedJob;
    impl GitJob for UnusedJob {
        fn cancellation(&self) -> crate::port::GitCancel {
            Arc::new(|| {})
        }
        fn run(self: Box<Self>) -> crate::port::GitCompletion {
            unreachable!("the warm-reader fixture never observes a snapshot")
        }
    }
    struct GraphJob(GitObservation<GitGraphPage>);
    impl GitReadJob<GitGraphPage> for GraphJob {
        fn cancellation(&self) -> crate::port::GitCancel {
            Arc::new(|| {})
        }
        fn run(
            self: Box<Self>,
        ) -> Result<GitObservation<GitGraphPage>, octarium_api::BackendError> {
            Ok(self.0)
        }
    }
    impl GitService for WarmService {
        fn prepare(&self, _: Option<GitMutation>) -> Box<dyn GitJob> {
            Box::new(UnusedJob)
        }
        fn prepare_graph(
            &self,
            query: GitGraphQuery,
        ) -> Result<Box<dyn GitReadJob<GitGraphPage>>, octarium_api::BackendError> {
            let revision = self.revision.fetch_add(1, Ordering::Relaxed) + 1;
            let commit = GitCommit {
                oid: "a".repeat(40),
                parents: Vec::new(),
                author: "Ada".into(),
                committed_at: 0,
                subject: "warm base".into(),
            };
            let branch = GitBranch {
                reference: "refs/heads/main".into(),
                oid: commit.oid.clone(),
                current: true,
                upstream: None,
                symbolic_target: None,
                remote: false,
            };
            let topology = GitBranchTopology {
                baseline: Some(branch.reference.clone()),
                nodes: vec![GitBranchNode {
                    branch: branch.clone(),
                    tip: commit.clone(),
                    parent: None,
                    base: None,
                    ahead: Some(0),
                    behind: Some(0),
                    commits: Vec::new(),
                }],
                worktrees: Vec::new(),
                limited: false,
            };
            Ok(Box::new(GraphJob(GitObservation {
                workspace: self.workspace.clone(),
                service: self.service.clone(),
                repository: self.repository.clone(),
                revision,
                observed_at: SystemTime::UNIX_EPOCH,
                value: GitGraphPage {
                    branches: vec![branch],
                    commits: vec![commit],
                    next: None,
                    topology: query.topology.then_some(topology),
                },
            })))
        }
    }

    let workspace = WorkspaceKey {
        backend: BackendId::parse("git-view").unwrap(),
        workspace: WorkspaceId::new(),
    };
    let repository = GitRepository {
        common_directory: "/repo/.git".into(),
        git_directory: "/repo/.git".into(),
        worktree_root: "/repo".into(),
        workspace_root: "/repo".into(),
    };
    let service_id = ServiceId {
        backend: BackendId::parse("git-view").unwrap(),
        epoch: 1,
    };
    let service = Arc::new(WarmService {
        workspace: workspace.clone(),
        service: service_id.clone(),
        repository: repository.clone(),
        revision: AtomicU64::new(0),
    });
    let scope = GitScope {
        workspace,
        request: 1,
        incarnation: 1,
    };
    let mut reader = GitReader::start().unwrap();
    reader.attach(
        scope.clone(),
        service_id.clone(),
        service.clone(),
        repository.workspace_root.clone(),
    );
    let run = |reader: &mut GitReader, action: GitAction| {
        let generation = reader.view.generation;
        reader.submit(GitIntent {
            scope: scope.clone(),
            generation,
            action,
        });
        for _ in 0..200 {
            if reader.tick() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        panic!("GitReader job timed out");
    };
    let query = |topology| GitGraphQuery {
        filter: Default::default(),
        limit: 100,
        cursor: None,
        topology,
    };
    run(&mut reader, GitAction::Graph(query(true)));
    run(&mut reader, GitAction::Graph(query(false)));
    let graph_revision = reader.view.graph.as_ref().unwrap().revision;
    let topology_revision = reader.view.topology.as_ref().unwrap().revision;

    // Leaving the project discards the live view; returning repaints from the
    // warm copy before any read is admitted.
    reader.withdraw();
    assert!(reader.view.graph.is_none() && reader.view.topology.is_none());
    reader.attach(
        scope.clone(),
        service_id.clone(),
        service.clone(),
        repository.workspace_root.clone(),
    );
    reader.reconcile_repository(Some(&repository));
    assert_eq!(
        reader.view.graph.as_ref().expect("warm graph").revision,
        graph_revision
    );
    assert_eq!(
        reader
            .view
            .topology
            .as_ref()
            .expect("warm topology")
            .revision,
        topology_revision
    );

    // A new service lifetime never inherits the previous one's observations.
    reader.withdraw();
    let next = ServiceId {
        epoch: service_id.epoch + 1,
        ..service_id.clone()
    };
    reader.attach(scope, next, service, repository.workspace_root.clone());
    reader.reconcile_repository(Some(&repository));
    assert!(reader.view.graph.is_none() && reader.view.topology.is_none());
}
