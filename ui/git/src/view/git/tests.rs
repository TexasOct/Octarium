use std::{collections::HashMap, sync::Arc, time::SystemTime};

use nsh_core::{ApproxTextEngine, Core, EventKind, EventPayload, MountItem, NodeId, element::Root};
use octarium_api::{BackendId, ServiceId, WorkspaceKey, git::*};
use octarium_domain::{settings::locale::SupportedLocale, workspace::WorkspaceId};

use super::*;

mod authority;

#[derive(Clone, PartialEq)]
struct Model {
    git: GitView,
    blocked: bool,
}
impl GitModel for Model {
    fn git(&self) -> &GitView {
        &self.git
    }
}
fn path(name: &str, index: GitChange, worktree: GitChange) -> GitPathStatus {
    GitPathStatus {
        path: GitPath::new(name.as_bytes().to_vec()).unwrap(),
        original_path: None,
        index,
        worktree,
        conflicted: false,
        submodule: None,
        index_lines: None,
        worktree_lines: None,
    }
}
fn model() -> Model {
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
    let snapshot = GitSnapshot {
        status: GitStatus {
            head: GitHead {
                branch: Some("main".into()),
                oid: Some("abcdef1234567890".into()),
                ..Default::default()
            },
            paths: vec![
                path("src/b.rs", GitChange::Modified, GitChange::Modified),
                path("src/a.rs", GitChange::Unchanged, GitChange::Untracked),
                path("conflict.rs", GitChange::Unmerged, GitChange::Unmerged),
            ],
        },
        log: vec![octarium_api::git::GitCommit {
            oid: "abcdef1234567890".into(),
            parents: Vec::new(),
            author: "Ada Lovelace".into(),
            committed_at: 0,
            subject: "history subject".into(),
        }],
        ..Default::default()
    };
    Model {
        git: GitView {
            scope: Some(GitScope {
                workspace: workspace.clone(),
                request: 1,
                incarnation: 1,
            }),
            generation: 7,
            overview: Some(Arc::new(
                octarium_api::observe::resources::GitOverview::Repository {
                    repository: repository.clone(),
                    status: snapshot.status.clone(),
                },
            )),
            presence: GitPresence::Repository,
            snapshot: Some(Arc::new(GitObservation {
                workspace,
                service: ServiceId {
                    backend: BackendId::parse("git-view").unwrap(),
                    epoch: 1,
                },
                repository,
                revision: 1,
                observed_at: SystemTime::UNIX_EPOCH,
                value: snapshot,
            })),
            ..Default::default()
        },
        blocked: false,
    }
}
thread_local! {
    static MODEL: RefCell<Option<Signal<Model>>> = const { RefCell::new(None) };
    static TILE: RefCell<Option<Signal<Option<tiled::GitTile>>>> = const { RefCell::new(None) };
    static COPY: RefCell<Option<Signal<Rc<RefCell<I18n>>>>> = const { RefCell::new(None) };
    static STEP: RefCell<Option<Box<dyn FnOnce()>>> = const { RefCell::new(None) };
    static FEEDBACK: RefCell<Vec<octarium_i18n::message::UiText>> = const { RefCell::new(Vec::new()) };
    static INTENTS: RefCell<Vec<GitIntent>> = const { RefCell::new(Vec::new()) };
    static REFUSE_NEXT: RefCell<Option<String>> = const { RefCell::new(None) };
}
#[component]
fn Fixture() -> impl IntoElement {
    build_fixture(false)
}

#[component]
fn TiledFixture() -> impl IntoElement {
    build_fixture(true)
}

fn build_fixture(tiled: bool) -> impl IntoElement {
    provide_context(crate::view::GitFeedback(Rc::new(|message, _level| {
        FEEDBACK.with(|slot| slot.borrow_mut().push(message));
    })));
    let model = signal(model());
    MODEL.with(|slot| *slot.borrow_mut() = Some(model));
    let copy = signal_with(
        Rc::new(RefCell::new(I18n::new(SupportedLocale::EnUs))),
        SignalEquals::Never,
    );
    COPY.with(|slot| *slot.borrow_mut() = Some(copy));
    let submit: Submit = Rc::new(|intent| {
        INTENTS.with(|slot| slot.borrow_mut().push(intent));
        REFUSE_NEXT
            .with(|slot| slot.borrow_mut().take())
            .map_or(Ok(()), Err)
    });
    let surface = if tiled {
        let tile = signal(None::<tiled::GitTile>);
        TILE.with(|slot| *slot.borrow_mut() = Some(tile));
        tiled::pane(
            model,
            computed(move || tile.get()),
            submit,
            computed(|| true),
            computed(|| false),
            tiled::TileControls {
                open: Rc::new(move |scope, target| {
                    tile.set(Some(tiled::GitTile { scope, target }))
                }),
                worktree_workspace: Rc::new(|_, _| None),
                open_workspace: Rc::new(|_| {}),
                toggle_maximized: Rc::new(|| {}),
                close: Rc::new(move || tile.set(None)),
            },
            copy.read_only(),
        )
        .into_element()
    } else {
        drawer_fixture(model, submit, copy.read_only())
    };
    view().flex_col().w_full().h_full().child(surface).child(
        style::action()
            .label("Fixture step")
            .on_press(|| {
                STEP.with(|slot| {
                    if let Some(step) = slot.borrow_mut().take() {
                        step();
                    }
                })
            })
            .child(text("Fixture step")),
    )
}

fn drawer_fixture(model: Signal<Model>, submit: Submit, copy: GitCopy) -> AnyElement {
    let mut pages = octarium_ui_surface::Registry::default();
    let blocked = computed(move || model.with(|m| m.blocked));
    let visible = computed(|| true);
    pages
        .register_drawer(move || GitDrawerPage {
            model,
            submit: submit.clone(),
            blocked,
            visible,
            copy,
        })
        .unwrap();
    let drawer = octarium_ui_surface::Surface::Drawer;
    assert_eq!(pages.descriptor(drawer, GIT_DRAWER.id), Some(GIT_DRAWER));
    pages.mount(drawer, GIT_DRAWER.id).unwrap().into_element()
}
#[test]
fn git_window_registers_as_a_dock_page() {
    use octarium_ui_surface::{Page, Registry, Surface};

    let mut pages = Registry::default();
    pages
        .register_dock(|| super::GitDockPage::<Model>::from_context())
        .expect("unique Git dock page");
    assert_eq!(
        pages.descriptor(Surface::Dock, super::GIT_DOCK.id),
        Some(<super::GitDockPage<Model> as Page>::DESCRIPTOR)
    );
    assert_eq!(
        <super::GitDockPage<Model> as Page>::DESCRIPTOR.id,
        super::GIT_DOCK.id
    );
}

#[test]
fn mounted_sidebar_shows_admission_failure_until_retry_or_scope_change() {
    const BUSY: &str = "Fixture Git mailbox unavailable";
    let mut ui = Mounted::new();
    let refresh = ui.target("Refresh");
    REFUSE_NEXT.with(|slot| *slot.borrow_mut() = Some(BUSY.into()));
    ui.press(refresh);
    assert!(ui.has(BUSY));
    ui.press(refresh);
    assert!(!ui.has(BUSY));
    INTENTS.with(|slot| {
        assert!(
            slot.borrow()
                .iter()
                .rev()
                .take(2)
                .all(|i| matches!(i.action, GitAction::Observe))
        );
    });

    REFUSE_NEXT.with(|slot| *slot.borrow_mut() = Some(BUSY.into()));
    ui.press(refresh);
    assert!(ui.has(BUSY));
    ui.update(|| {
        MODEL.with(|slot| {
            slot.borrow()
                .unwrap()
                .update(|m| m.git.scope.as_mut().unwrap().incarnation += 1);
        })
    });
    assert!(!ui.has(BUSY));
}

#[test]
fn tiled_graph_reloads_once_after_repository_authority_returns() {
    let mut ui = Mounted::mount(true);
    ui.update(|| {
        let model = MODEL.with(|slot| slot.borrow().unwrap());
        let scope = model.with_untracked(|m| m.git.scope.clone().unwrap());
        TILE.with(|slot| {
            slot.borrow().unwrap().set(Some(tiled::GitTile {
                scope,
                target: None,
            }))
        });
    });
    assert_eq!(
        INTENTS.with(|slot| std::mem::take(&mut *slot.borrow_mut()).len()),
        1
    );
    ui.update(|| {
        MODEL.with(|slot| {
            slot.borrow().unwrap().update(|m| {
                m.git.generation += 1;
                m.git.overview = None;
                m.git.presence = GitPresence::Failed;
            })
        })
    });
    assert!(INTENTS.with(|slot| slot.borrow().is_empty()));
    ui.update(|| {
        MODEL.with(|slot| {
            slot.borrow().unwrap().update(|m| {
                m.git.presence = GitPresence::Repository;
                m.git.overview = model().git.overview;
            })
        })
    });
    INTENTS.with(|slot| {
        let intents = std::mem::take(&mut *slot.borrow_mut());
        assert_eq!(intents.len(), 1);
        assert_eq!(intents[0].generation, 8);
        assert!(matches!(&intents[0].action, GitAction::Graph(query) if query.cursor.is_none()));
    });
    ui.update(|| {
        MODEL.with(|slot| {
            slot.borrow().unwrap().update(|m| {
                m.git.generation += 1;
                m.git.graph_error = Some("Fixture graph failure".into());
            })
        })
    });
    assert!(INTENTS.with(|slot| slot.borrow().is_empty()));
}

#[test]
fn tiled_topology_waits_for_the_reader_and_recovers_with_repository_authority() {
    let mut ui = Mounted::mount(true);
    let update_git = |change: fn(&mut GitView)| {
        move || MODEL.with(|slot| slot.borrow().unwrap().update(|m| change(&mut m.git)))
    };
    ui.update(|| {
        let model = MODEL.with(|slot| slot.borrow().unwrap());
        let scope = model.with_untracked(|m| m.git.scope.clone().unwrap());
        model.update(|m| m.git.loading = true);
        TILE.with(|slot| {
            slot.borrow().unwrap().set(Some(tiled::GitTile {
                scope,
                target: None,
            }))
        });
    });
    ui.press(ui.target("Branch ancestry"));
    assert!(INTENTS.with(|slot| slot.borrow().is_empty()));

    let expect_topology = |generation| {
        INTENTS.with(|slot| {
            let intents = std::mem::take(&mut *slot.borrow_mut());
            assert_eq!(intents.len(), 1);
            assert_eq!(intents[0].generation, generation);
            assert!(matches!(&intents[0].action, GitAction::Graph(query) if query.topology));
        })
    };
    ui.update(update_git(|git| {
        git.loading = false;
        git.generation = 8;
    }));
    expect_topology(8);
    ui.update(update_git(|git| {
        git.topology_error = Some("Fixture topology failure".into());
        git.generation = 9;
    }));
    assert!(INTENTS.with(|slot| slot.borrow().is_empty()));
    ui.press(ui.target("Refresh"));
    expect_topology(9);

    ui.update(update_git(|git| {
        git.overview = None;
        git.presence = GitPresence::Failed;
        git.generation = 10;
    }));
    assert!(INTENTS.with(|slot| slot.borrow().is_empty()));
    ui.update(update_git(|git| {
        git.overview = model().git.overview;
        git.presence = GitPresence::Repository;
    }));
    expect_topology(10);
}

#[test]
fn tiled_graph_continuation_failure_requires_explicit_retry() {
    let mut ui = Mounted::mount(true);
    ui.update(|| {
        MODEL.with(|slot| {
            let scope = slot
                .borrow()
                .unwrap()
                .with_untracked(|m| m.git.scope.clone().unwrap());
            TILE.with(|tile| {
                tile.borrow().unwrap().set(Some(tiled::GitTile {
                    scope,
                    target: None,
                }))
            });
        })
    });
    let cursor = INTENTS.with(|slot| {
        let mut intents = slot.borrow_mut();
        assert_eq!(intents.len(), 1);
        let GitAction::Graph(query) = intents.pop().unwrap().action else {
            panic!("expected graph query")
        };
        GitGraphCursor {
            filter: query.filter,
            tips: vec!["a".repeat(40)],
            offset: 1,
        }
    });
    let fixture_cursor = cursor.clone();
    ui.update(move || {
        MODEL.with(|slot| {
            slot.borrow().unwrap().update(|m| {
                let snapshot = m.git.snapshot.as_ref().unwrap();
                let commit = GitCommit {
                    oid: fixture_cursor.tips[0].clone(),
                    subject: "retained graph page".into(),
                    ..snapshot.value.log[0].clone()
                };
                m.git.graph_filter = Some(fixture_cursor.filter.clone());
                m.git.graph = Some(Arc::new(GitObservation {
                    workspace: snapshot.workspace.clone(),
                    service: snapshot.service.clone(),
                    repository: snapshot.repository.clone(),
                    revision: 2,
                    observed_at: snapshot.observed_at,
                    value: GitGraphPage {
                        branches: vec![],
                        commits: vec![commit],
                        next: Some(fixture_cursor),
                        topology: None,
                    },
                }));
            })
        })
    });
    let list = *ui.load_more_lists.last().expect("graph list");
    let more = ui.target("Load more commits");
    let expect_continuation = || {
        INTENTS.with(|slot| {
        let mut intents = slot.borrow_mut();
        assert_eq!(intents.len(), 1);
        assert!(matches!(intents.pop().unwrap().action, GitAction::Graph(q) if q.cursor.as_ref() == Some(&cursor) && q.filter == cursor.filter));
    })
    };
    let _ = ui
        .core
        .component_event(list, EventKind::LoadMore, &EventPayload::None);
    ui.commit();
    expect_continuation();
    ui.update(|| {
        MODEL.with(|slot| {
            slot.borrow().unwrap().update(|m| {
                m.git.generation += 1;
                m.git.graph_error = Some("Fixture page failure".into());
            })
        })
    });
    let _ = ui
        .core
        .component_event(list, EventKind::LoadMore, &EventPayload::None);
    ui.commit();
    assert!(ui.has("retained graph page"));
    assert!(ui.has("Fixture page failure"));
    assert!(INTENTS.with(|slot| slot.borrow().is_empty()));
    ui.press(more);
    expect_continuation();
}

#[test]
fn tiled_graph_row_previews_then_opens_exact_commit() {
    let mut ui = Mounted::mount(true);
    ui.update(|| {
        let scope = MODEL.with(|slot| {
            slot.borrow()
                .unwrap()
                .with_untracked(|m| m.git.scope.clone().unwrap())
        });
        TILE.with(|slot| {
            slot.borrow().unwrap().set(Some(tiled::GitTile {
                scope,
                target: None,
            }))
        });
    });
    let tabs = ["Commit details", "Commit graph", "Branch ancestry"]
        .map(|label| ui.core.measure(ui.target(label)).expect("tab layout").frame);
    let total_span = tabs[2].origin.x.0 + tabs[2].size.width.0 - tabs[0].origin.x.0;
    assert!(total_span <= dimension::GIT_VIEW_SELECTOR_WIDTH);
    for tab in tabs {
        assert!(tab.size.width.0 >= 100.0 && tab.size.height.0 >= 28.0);
    }
    for pair in tabs.windows(2) {
        assert!((pair[0].size.width.0 - pair[1].size.width.0).abs() <= 1.0);
        assert!(pair[0].origin.x.0 < pair[1].origin.x.0);
    }
    let query = INTENTS.with(|slot| {
        let mut intents = slot.borrow_mut();
        assert_eq!(intents.len(), 1);
        let GitAction::Graph(query) = intents.pop().unwrap().action else {
            panic!("expected graph query")
        };
        query
    });
    ui.update(move || {
        MODEL.with(|slot| {
            slot.borrow().unwrap().update(|m| {
                let snapshot = m.git.snapshot.as_ref().unwrap();
                let older = GitCommit {
                    oid: "b".repeat(40),
                    subject: "other commit".into(),
                    ..snapshot.value.log[0].clone()
                };
                let commit = GitCommit {
                    oid: "a".repeat(40),
                    parents: vec![older.oid.clone()],
                    subject: "graph-only commit".into(),
                    ..older.clone()
                };
                m.git.graph_filter = Some(query.filter);
                m.git.graph = Some(Arc::new(GitObservation {
                    workspace: snapshot.workspace.clone(),
                    service: snapshot.service.clone(),
                    repository: snapshot.repository.clone(),
                    revision: 2,
                    observed_at: snapshot.observed_at,
                    value: GitGraphPage {
                        branches: vec![],
                        commits: vec![commit, older],
                        next: None,
                        topology: None,
                    },
                }));
            })
        })
    });
    let header = ui.text_bounds("Commit & refs");
    let subject = ui.text_bounds("graph-only commit");
    assert!((header.page.x.0 - subject.page.x.0).abs() <= 1.0);
    assert!(header.page.y.0 < subject.page.y.0);
    let row_label = format!("graph-only commit · {}", head::short_oid(&"a".repeat(40)));
    let row = ui.target(&row_label);
    ui.press_with_clicks(row, 1);
    let target = INTENTS.with(|slot| {
        let mut intents = slot.borrow_mut();
        assert_eq!(intents.len(), 1);
        let GitAction::Changes(target) = intents.pop().unwrap().action else {
            panic!("expected preview read")
        };
        assert_eq!(target.commit.oid, "a".repeat(40));
        target
    });
    let file = GitCommitFile {
        path: GitPath::new(b"src/git/preview.rs").unwrap(),
        original_path: None,
        change: GitChange::Modified,
        old_mode: "100644".into(),
        new_mode: "100644".into(),
        old_oid: "c".repeat(40),
        new_oid: "d".repeat(40),
    };
    let manifest_file = file.clone();
    let preview_target = target.clone();
    ui.update(move || {
        MODEL.with(|slot| {
            slot.borrow().unwrap().update(|m| {
                m.git.changes = Some(Arc::new(GitCommitChanges {
                    commit: preview_target.commit.clone(),
                    base: preview_target.comparison_base(),
                    files: vec![manifest_file],
                    parent_commits: Vec::new(),
                    author_email: String::new(),
                    body: "mounted fixture commit body".into(),
                    refs: Vec::new(),
                    lines: Vec::new(),
                }));
                m.git.target = Some(preview_target);
            })
        })
    });
    ui.press(ui.target("Modified · src/git/preview.rs"));
    INTENTS.with(|slot| {
        let mut intents = slot.borrow_mut();
        assert_eq!(intents.len(), 1);
        assert!(matches!(&intents.pop().unwrap().action, GitAction::Diff(t, f, false) if t == &target && f == &file));
    });
    ui.update(move || {
        MODEL.with(|slot| {
            slot.borrow().unwrap().update(|m| {
                m.git.diff = Some(Arc::new(GitCommitDiff {
                    base: target.comparison_base(),
                    oid: target.commit.oid,
                    file,
                    content: GitDiffContent::Text(
                        "@@ -1 +1 @@\n-old\n+exact_preview_patch\n".into(),
                    ),
                }));
            })
        })
    });
    assert!(ui.has("+exact_preview_patch"));
    let summary = ui.text_bounds("mounted fixture commit body");
    let close = ui.core.measure(ui.target("Close commit preview")).unwrap();
    assert!(close.page.x.0 > summary.page.x.0 + summary.frame.size.width.0);
    ui.press(ui.target("Toggle file list"));
    assert!(ui.has("mounted fixture commit body"));
    assert!(ui.has("+exact_preview_patch"));
    ui.press(ui.target("Toggle file list"));
    ui.core
        .set_viewport(Size::new(Points(360.0), Points(700.0)));
    ui.commit();
    let summary = ui.text_bounds("mounted fixture commit body");
    let close = ui.core.measure(ui.target("Close commit preview")).unwrap();
    assert!(close.page.y.0 > summary.page.y.0);
    assert!(close.page.x.0 + close.frame.size.width.0 <= 361.0);

    // Reflow the same mounted preview, with an accepted patch and all actions.
    // At this width the path gets its own line; icon hit areas do not shrink.
    ui.core
        .set_viewport(Size::new(Points(280.0), Points(700.0)));
    ui.commit();
    let identity = ui.text_bounds("src/git/preview.rs");
    let actions = [
        "Copy file path",
        "Ignore whitespace",
        "Wrap lines",
        "Toggle side-by-side diff",
        "Open commit details",
        "Close commit preview",
    ]
    .map(|label| {
        ui.labels
            .iter()
            .filter(|(_, value)| value.as_str() == label)
            .filter_map(|(id, _)| ui.core.measure(*id))
            .find(|bounds| bounds.frame.size.width.0 > 0.0 && bounds.frame.size.height.0 > 0.0)
            .unwrap_or_else(|| panic!("missing laid-out action {label}"))
    });
    assert!(
        actions[0].page.y.0 >= identity.page.y.0 + identity.frame.size.height.0,
        "identity {identity:?}, actions {actions:?}"
    );
    for action in actions {
        assert!(action.frame.size.width.0 >= 24.0 && action.frame.size.height.0 >= 24.0);
        assert!(action.page.x.0 >= 0.0 && action.page.x.0 + action.frame.size.width.0 <= 281.0);
    }
    for pair in actions.windows(2) {
        assert!(pair[0].page.x.0 + pair[0].frame.size.width.0 <= pair[1].page.x.0);
    }
    ui.press(ui.target("Close commit preview"));
    assert!(!ui.has("exact_preview_patch"));
    assert!(INTENTS.with(|slot| slot.borrow().is_empty()));
    ui.press_with_clicks(ui.target(&row_label), 1);
    ui.update(|| {
        TILE.with(|slot| {
            assert!(
                slot.borrow().unwrap().with_untracked(|tile| tile
                    .as_ref()
                    .unwrap()
                    .target
                    .is_none())
            );
        })
    });
    ui.press_with_clicks(ui.target(&row_label), 2);
    assert!(ui.has("mounted fixture commit body"));
    assert!(
        INTENTS.with(|slot| slot.borrow().is_empty()),
        "opening cached preview must not issue another read"
    );
}

#[test]
fn graph_preserves_subject_space_and_observed_refs_at_the_table_breakpoint() {
    let mut ui = Mounted::mount(true);
    ui.update(|| {
        let model = MODEL.with(|slot| slot.borrow().unwrap());
        let scope = model.with_untracked(|m| m.git.scope.clone().unwrap());
        TILE.with(|slot| {
            slot.borrow().unwrap().set(Some(tiled::GitTile {
                scope,
                target: None,
            }))
        });
    });
    let filter = INTENTS.with(|slot| match slot.borrow_mut().pop().unwrap().action {
        GitAction::Graph(query) => query.filter,
        _ => panic!("expected graph query"),
    });
    let subject = "A long graph row that leaves room for the title while displaying branch labels";
    ui.update(move || {
        MODEL.with(|slot| {
            slot.borrow().unwrap().update(|m| {
                let snapshot = m.git.snapshot.as_ref().unwrap();
                let oid = snapshot.value.log[0].oid.clone();
                let mut commit = snapshot.value.log[0].clone();
                commit.subject = subject.into();
                m.git.graph_filter = Some(filter);
                m.git.graph = Some(Arc::new(GitObservation {
                    workspace: snapshot.workspace.clone(),
                    service: snapshot.service.clone(),
                    repository: snapshot.repository.clone(),
                    revision: 2,
                    observed_at: snapshot.observed_at,
                    value: GitGraphPage {
                        branches: ["refs/heads/main", "refs/remotes/origin/main"]
                            .map(|reference| GitBranch {
                                reference: reference.into(),
                                oid: oid.clone(),
                                current: reference.starts_with("refs/heads/"),
                                upstream: None,
                                symbolic_target: None,
                                remote: reference.starts_with("refs/remotes/"),
                            })
                            .into(),
                        commits: vec![commit],
                        next: None,
                        topology: None,
                    },
                }));
            })
        });
    });
    for width in [620.0, 680.0, 740.0, 800.0] {
        ui.core
            .set_viewport(Size::new(Points(width), Points(700.0)));
        ui.commit();
        let heading = ui.text_bounds("Commit & refs");
        // Each ref is now its own chip: a dot plus insets sit between the
        // column edge and the first glyph.
        let head_ref = ui.text_bounds("HEAD → main");
        let origin_ref = ui.text_bounds("origin/main");
        let title = ui.text_bounds(subject);
        let author_heading = ui.text_bounds("Author");
        let author = ui.text_bounds("Ada Lovelace");
        assert!((head_ref.page.x.0 - heading.page.x.0).abs() <= 26.0);
        assert!(origin_ref.page.x.0 > head_ref.page.x.0);
        assert!((author.page.x.0 - author_heading.page.x.0).abs() <= 1.0);
        assert!(title.page.x.0 + title.frame.size.width.0 <= author.page.x.0);
        // Ref chips carry their own dot and insets, so the subject keeps a
        // little less room than the previous single joined label.
        assert!(title.frame.size.width.0 >= 140.0, "{title:?} at {width}");
    }
    ui.core
        .set_viewport(Size::new(Points(619.0), Points(700.0)));
    ui.commit();
    assert!(ui.text_bounds(subject).frame.size.width.0 > 250.0);
    ui.update(|| {
        MODEL.with(|slot| {
            slot.borrow().unwrap().update(|m| {
                if let octarium_api::observe::resources::GitOverview::Repository {
                    status, ..
                } = Arc::make_mut(m.git.overview.as_mut().unwrap())
                {
                    status.head.branch = None;
                }
            })
        })
    });
    assert!(ui.text_bounds("HEAD").frame.size.width.0 > 0.0);
    assert!(ui.text_bounds("main").frame.size.width.0 > 0.0);
    assert!(ui.text_bounds("origin/main").frame.size.width.0 > 0.0);
    assert!(INTENTS.with(|slot| slot.borrow().is_empty()));
}

#[test]
fn tiled_detail_stacks_at_narrow_width_without_losing_its_file_controls() {
    let mut ui = Mounted::mount(true);
    let file_path = "packages/one-very-long-section/src/an-unusually-long-file-for-diff-layout.rs";
    ui.update(move || {
        let model = MODEL.with(|slot| slot.borrow().unwrap());
        let tile = model.with_untracked(|m| {
            let page = m.git.snapshot.as_ref().unwrap();
            tiled::GitTile {
                scope: m.git.scope.clone().unwrap(),
                target: Some(GitCommitTarget {
                    workspace: page.workspace.clone(),
                    service: page.service.clone(),
                    repository: page.repository.clone(),
                    commit: page.value.log[0].clone(),
                    range_base: None,
                }),
            }
        });
        let target = tile.target.clone().unwrap();
        let file = GitCommitFile {
            path: GitPath::new(file_path.as_bytes()).unwrap(),
            original_path: None,
            change: GitChange::Modified,
            old_mode: "100644".into(),
            new_mode: "100644".into(),
            old_oid: "b".repeat(40),
            new_oid: "c".repeat(40),
        };
        model.update(|m| {
            m.git.changes = Some(Arc::new(GitCommitChanges {
                commit: target.commit.clone(),
                base: None,
                files: vec![file.clone()],
                parent_commits: Vec::new(),
                author_email: String::new(),
                body: String::new(),
                refs: Vec::new(),
                lines: vec![Some(GitLineStats {
                    added: 12,
                    removed: 4,
                })],
            }));
            m.git.diff = Some(Arc::new(GitCommitDiff {
                oid: target.commit.oid.clone(),
                base: None,
                file,
                content: GitDiffContent::Text("@@ -1 +1 @@\n-old\n+new\n".into()),
            }));
            m.git.target = Some(target);
        });
        TILE.with(|slot| slot.borrow().unwrap().set(Some(tile)));
    });
    let measure_action = |ui: &Mounted, label: &str| ui.core.measure(ui.target(label)).unwrap();
    let wide_file = measure_action(&ui, "Toggle flat file list");
    let wide_patch = measure_action(&ui, "Toggle file list");
    assert!(wide_patch.page.x.0 > wide_file.page.x.0);
    assert!((wide_patch.page.y.0 - wide_file.page.y.0).abs() < 4.0);

    ui.core
        .set_viewport(Size::new(Points(360.0), Points(700.0)));
    ui.commit();
    let stacked_file = measure_action(&ui, "Toggle flat file list");
    let stacked_patch = measure_action(&ui, "Toggle file list");
    assert!(stacked_patch.page.y.0 > stacked_file.page.y.0 + stacked_file.frame.size.height.0);
    let file = measure_action(&ui, &format!("Modified · {file_path}"));
    let text_on_file_row = |value: &str| {
        ui.texts
            .iter()
            .filter(|(_, text)| text.as_str() == value)
            .filter_map(|(id, _)| ui.core.measure(*id))
            .find(|text| {
                text.frame.size.width.0 > 0.0
                    && text.page.y.0 >= file.page.y.0
                    && text.page.y.0 < file.page.y.0 + file.frame.size.height.0
            })
            .unwrap_or_else(|| panic!("missing {value} on file row {file:?}"))
    };
    let leaf = text_on_file_row("an-unusually-long-file-for-diff-layout.rs");
    let add = text_on_file_row("+12");
    let remove = text_on_file_row("−4");
    assert!(leaf.page.x.0 >= file.page.x.0 + dimension::FILE_TREE_ICON);
    assert!(leaf.page.x.0 + leaf.frame.size.width.0 <= add.page.x.0 + 1.0);
    assert!(add.page.x.0 + add.frame.size.width.0 <= remove.page.x.0 + 1.0);
    assert!(remove.page.x.0 + remove.frame.size.width.0 <= file.page.x.0 + file.frame.size.width.0);
    let path = ui.text_bounds(file_path);
    let copy = measure_action(&ui, "Copy file path");
    assert!(path.page.x.0 + path.frame.size.width.0 <= copy.page.x.0 + 1.0);
    ui.press(ui.target("Toggle file list"));
    let expanded = measure_action(&ui, "Toggle file list");
    assert!(expanded.page.y.0 < stacked_patch.page.y.0);
    assert!(INTENTS.with(|slot| slot.borrow().is_empty()));
}

#[test]
fn tiled_inspector_reads_latest_target_when_competing_read_settles() {
    let mut ui = Mounted::mount(true);
    ui.update(|| {
        let model = MODEL.with(|slot| slot.borrow().unwrap());
        let tile = TILE.with(|slot| slot.borrow().unwrap());
        let (scope, older, latest) = model.with_untracked(|m| {
            let page = m.git.snapshot.as_ref().unwrap();
            let older = GitCommitTarget {
                workspace: page.workspace.clone(),
                service: page.service.clone(),
                repository: page.repository.clone(),
                commit: page.value.log[0].clone(),
                range_base: None,
            };
            let mut latest = older.clone();
            latest.commit.oid = "a".repeat(40);
            latest.commit.subject = "latest selection".into();
            (m.git.scope.clone().unwrap(), older, latest)
        });
        model.update(|m| {
            m.git.loading = true;
            m.git.generation = 8;
            m.git.target = Some(older.clone());
            Arc::make_mut(m.git.snapshot.as_mut().unwrap())
                .value
                .log
                .push(latest.commit.clone());
        });
        tile.set(Some(tiled::GitTile {
            scope: scope.clone(),
            target: Some(older),
        }));
        tile.set(Some(tiled::GitTile {
            scope,
            target: Some(latest),
        }));
    });
    assert!(INTENTS.with(|slot| slot.borrow().is_empty()));
    ui.update(|| MODEL.with(|slot| slot.borrow().unwrap().update(|m| m.git.loading = false)));
    INTENTS.with(|slot| {
        let intents = slot.borrow();
        assert_eq!(intents.len(), 1);
        assert_eq!(intents[0].generation, 8);
        assert!(matches!(&intents[0].action, GitAction::Changes(target) if target.commit.subject == "latest selection"));
    });
    ui.update(|| MODEL.with(|slot| slot.borrow().unwrap().update(|m| m.blocked = true)));
    assert_eq!(INTENTS.with(|slot| slot.borrow().len()), 1);
}

struct Mounted {
    core: Core<ApproxTextEngine>,
    labels: HashMap<NodeId, String>,
    texts: HashMap<NodeId, String>,
    vertical_scrolls: Vec<NodeId>,
    load_more_lists: Vec<NodeId>,
}
impl Mounted {
    fn new() -> Self {
        Self::mount(false)
    }
    fn mount(tiled: bool) -> Self {
        INTENTS.with(|slot| slot.borrow_mut().clear());
        REFUSE_NEXT.with(|slot| slot.borrow_mut().take());
        FEEDBACK.with(|slot| slot.borrow_mut().clear());
        let mut core = Core::new(
            ApproxTextEngine,
            nsh_core::Size::new(Points(800.0), Points(700.0)),
        );
        core.set_components(nsh_base::registry());
        if tiled {
            core.mount_root(&Root::new::<TiledFixture>(|| ()));
        } else {
            core.mount_root(&Root::new::<Fixture>(|| ()));
        }
        let mut ui = Self {
            core,
            labels: HashMap::new(),
            texts: HashMap::new(),
            vertical_scrolls: Vec::new(),
            load_more_lists: Vec::new(),
        };
        ui.commit();
        ui
    }
    fn commit(&mut self) {
        // The split group positions its grip after measuring the two panels.
        for _ in 0..24 {
            let mut events = Vec::new();
            self.core.take_events(&mut events);
            for event in events {
                match event {
                    nsh_core::element::JsEvent::LayoutListener {
                        host,
                        id,
                        listener,
                        frame,
                    } => {
                        self.core.component_layout(host, id, &listener, frame);
                    }
                    nsh_core::element::JsEvent::Event(id, kind, payload) => {
                        self.core.component_event(id, kind, &payload);
                    }
                    _ => {}
                }
            }
            self.core.run_component_tasks();
            self.commit_frame();
        }
    }
    fn commit_frame(&mut self) {
        if let Some(batch) = self.core.commit() {
            for item in batch.items {
                match item {
                    MountItem::ViewProps { id, props } => {
                        if let Some(label) = props.accessibility.label {
                            self.labels.insert(id, label.to_string());
                        }
                    }
                    MountItem::AccessibilityLabel { id, label } => {
                        if let Some(label) = label {
                            self.labels.insert(id, label.to_string());
                        } else {
                            self.labels.remove(&id);
                        }
                    }
                    MountItem::Text { id, text, .. } => {
                        self.texts.insert(id, text.text.clone());
                    }
                    MountItem::ScrollConfig {
                        id,
                        horizontal: false,
                        ..
                    } => {
                        if !self.vertical_scrolls.contains(&id) {
                            self.vertical_scrolls.push(id);
                        }
                    }
                    MountItem::Events { id, events } => {
                        if events.contains(EventKind::LoadMore)
                            && !self.load_more_lists.contains(&id)
                        {
                            self.load_more_lists.push(id);
                        }
                    }
                    MountItem::Delete { id } => {
                        self.labels.remove(&id);
                        self.texts.remove(&id);
                        self.vertical_scrolls.retain(|scroll| *scroll != id);
                        self.load_more_lists.retain(|list| *list != id);
                    }
                    _ => {}
                }
            }
        }
    }
    fn target(&self, label: &str) -> NodeId {
        *self
            .labels
            .iter()
            .find(|(_, value)| value.as_str() == label)
            .unwrap_or_else(|| panic!("missing label {label}"))
            .0
    }
    fn press(&mut self, id: NodeId) {
        let _ = self
            .core
            .component_event(id, EventKind::Press, &EventPayload::None);
        self.commit();
    }
    fn press_with_clicks(&mut self, id: NodeId, clicks: u32) {
        assert!(self.core.component_event(
            id,
            EventKind::Press,
            &EventPayload::Press(nsh_core::PressEvent {
                clicks,
                ..Default::default()
            })
        ));
        self.commit();
    }
    fn update(&mut self, f: impl FnOnce() + 'static) {
        STEP.with(|slot| *slot.borrow_mut() = Some(Box::new(f)));
        self.press(self.target("Fixture step"));
    }
    fn has(&self, text: &str) -> bool {
        self.texts.values().any(|value| value.contains(text))
    }

    fn text_bounds(&self, text: &str) -> nsh_core::Measurement {
        let id = self
            .texts
            .iter()
            .filter(|(_, value)| value.contains(text))
            .filter_map(|(id, _)| self.core.measure(*id))
            .find(|bounds| bounds.frame.size.width.0 > 0.0 && bounds.frame.size.height.0 > 0.0)
            .unwrap_or_else(|| panic!("missing laid-out text {text}"));
        id
    }
}
#[test]
fn groups_keep_index_and_disk_independent_and_conflicts_exclusive() {
    let model = model();
    let snapshot = &model.git.snapshot.unwrap().value.status;
    let unstaged = status::rows(&snapshot.paths, status::Group::Unstaged);
    assert_eq!(unstaged.len(), 2);
    assert_eq!(unstaged[0].path.as_bytes(), b"src/a.rs");
    assert_eq!(
        status::rows(&snapshot.paths, status::Group::Staged).len(),
        1
    );
    assert_eq!(
        status::rows(&snapshot.paths, status::Group::Conflicts).len(),
        1
    );
    assert_eq!(
        status::path_parts(&unstaged[0].path),
        ("src/".into(), "a.rs".into())
    );
}
#[test]
fn mounted_tabs_switch_auto_refresh_and_resize_commit_detail_split() {
    let mut ui = Mounted::new();
    // Changes tab starts active; the log tab is hidden until selected.
    assert!(ui.has("Unstaged (2)"));
    assert!(!ui.has("Latest 100"));
    assert!(!ui.has("Latest"));
    INTENTS.with(|slot| slot.borrow_mut().clear());

    let log_tab = ui.target("Log");
    let changes_tab = ui.target("Changes");
    let wide_changes = ui.core.measure(changes_tab).unwrap();
    let wide_log = ui.core.measure(log_tab).unwrap();
    let wide_span = wide_log.page.x.0 + wide_log.frame.size.width.0 - wide_changes.page.x.0;
    assert!(wide_span <= dimension::GIT_SIDEBAR_SELECTOR_WIDTH);
    ui.core
        .set_viewport(Size::new(Points(218.0), Points(700.0)));
    ui.commit();
    let changes = ui.core.measure(changes_tab).unwrap();
    let log = ui.core.measure(log_tab).unwrap();
    assert!(log.frame.size.width.0 < wide_log.frame.size.width.0);
    assert!((changes.frame.size.width.0 - log.frame.size.width.0).abs() <= 1.0);
    assert!(changes.frame.size.height.0 >= dimension::GIT_FIELD_HEIGHT);
    assert_eq!(changes.frame.size.height, log.frame.size.height);
    assert!(changes.page.x.0 + changes.frame.size.width.0 <= log.page.x.0);
    assert!(log.page.x.0 + log.frame.size.width.0 <= 218.0);
    ui.core
        .set_viewport(Size::new(Points(800.0), Points(700.0)));
    ui.commit();
    ui.press(log_tab);
    assert!(!ui.has("Latest 100"));
    INTENTS.with(|slot| {
        let intents = slot.borrow();
        assert_eq!(intents.len(), 1);
        assert!(matches!(
            intents[0].action,
            GitAction::Log(GitLogPage::Latest(LOG_PAGE))
        ));
    });

    // Selecting a commit on the Log tab opens the resizable commit detail split.
    ui.update(|| {
        MODEL.with(|slot| {
            slot.borrow().unwrap().update(|m| {
                let snapshot = m.git.snapshot.as_ref().unwrap();
                let target = GitCommitTarget {
                    service: snapshot.service.clone(),
                    workspace: snapshot.workspace.clone(),
                    repository: snapshot.repository.clone(),
                    commit: snapshot.value.log[0].clone(),
                    range_base: None,
                };
                m.git.target = Some(target);
                m.git.changes = Some(Arc::new(GitCommitChanges {
                    commit: snapshot.value.log[0].clone(),
                    base: None,
                    files: Vec::new(),
                    parent_commits: Vec::new(),
                    author_email: String::new(),
                    body: String::new(),
                    refs: Vec::new(),
                    lines: Vec::new(),
                }));
            })
        })
    });
    let grip = ui.target("Resize tile");
    let divider = ui.core.measure(grip).expect("divider geometry");
    assert!(divider.frame.size.height.0 > 0.0);
    let before_y = divider.page.y.0;
    assert!(ui.core.component_event(
        grip,
        EventKind::AccessibilityAction,
        &EventPayload::Map(vec![(
            "actionName",
            nsh_core::PayloadValue::Str("increment".into())
        )]),
    ));
    ui.commit();
    let after_y = ui.core.measure(grip).expect("divider geometry").page.y.0;
    assert!(after_y > before_y, "upper commit list must grow");
    ui.press_with_clicks(grip, 1);
    assert_eq!(ui.core.measure(grip).unwrap().page.y.0, after_y);
    ui.press_with_clicks(grip, 2);
    assert_eq!(ui.core.measure(grip).unwrap().page.y.0, before_y);

    // When scrolled into an older window, "Latest" jumps back and refreshes.
    ui.update(|| {
        MODEL.with(|slot| {
            slot.borrow().unwrap().update(|m| {
                m.git.log_offset = 100;
            })
        })
    });
    INTENTS.with(|slot| slot.borrow_mut().clear());
    let latest = ui.target("Latest");
    ui.press(latest);
    INTENTS.with(|slot| {
        let intents = slot.borrow();
        assert_eq!(intents.len(), 1);
        assert!(matches!(
            intents[0].action,
            GitAction::Log(GitLogPage::Latest(LOG_PAGE))
        ));
    });

    // Switching back to Changes does not dispatch an extra Log refresh.
    INTENTS.with(|slot| slot.borrow_mut().clear());
    let changes_tab = ui.target("Changes");
    ui.press(changes_tab);
    INTENTS.with(|slot| assert!(slot.borrow().is_empty()));
}

#[test]
fn mounted_log_scroll_down_loads_older_commits_even_across_busy_refresh() {
    let mut ui = Mounted::new();
    ui.update(|| {
        MODEL.with(|slot| {
            slot.borrow().unwrap().update(|m| {
                let snapshot = Arc::make_mut(m.git.snapshot.as_mut().unwrap());
                snapshot.value.log = (0..100)
                    .map(|i| GitCommit {
                        oid: format!("{i:040x}"),
                        parents: Vec::new(),
                        author: "Ada".into(),
                        committed_at: 0,
                        subject: format!("commit {i}"),
                    })
                    .collect();
                m.git.log_has_older = true;
                m.git.loading = true;
            })
        })
    });
    // Switching to Log while loading=true defers Latest(100) refresh.
    let log_tab = ui.target("Log");
    ui.press(log_tab);
    INTENTS.with(|slot| assert!(slot.borrow().is_empty()));

    // Firing LoadMore while loading is busy queues the older-page request.
    let list_id = *ui.load_more_lists.last().expect("virtual list node");
    assert!(
        ui.core
            .component_event(list_id, EventKind::LoadMore, &EventPayload::None)
    );
    ui.commit();
    INTENTS.with(|slot| assert!(slot.borrow().is_empty()));

    // Settling the initial load flushes deferred Latest(100) first while keeping
    // the queued older-page load, which then fires as soon as Latest settles.
    ui.update(|| {
        MODEL.with(|slot| {
            slot.borrow().unwrap().update(|m| {
                m.git.loading = false;
            })
        })
    });
    INTENTS.with(|slot| {
        let intents = slot.borrow();
        assert_eq!(intents.len(), 1);
        assert!(matches!(
            intents[0].action,
            GitAction::Log(GitLogPage::Latest(LOG_PAGE))
        ));
    });
    INTENTS.with(|slot| slot.borrow_mut().clear());
    ui.update(|| {
        MODEL.with(|slot| {
            slot.borrow().unwrap().update(|m| {
                m.git.loading = true;
            })
        })
    });
    ui.update(|| {
        MODEL.with(|slot| {
            slot.borrow().unwrap().update(|m| {
                m.git.loading = false;
            })
        })
    });
    INTENTS.with(|slot| {
        let intents = slot.borrow();
        assert_eq!(intents.len(), 1);
        assert!(matches!(
            intents[0].action,
            GitAction::Log(GitLogPage::Older {
                skip: 100,
                count: LOG_PAGE
            })
        ));
    });

    // Advance snapshot to 200 commits and verify scrolling down near the bottom
    // via ScrollEvent triggers the next page (skip = 200).
    ui.update(|| {
        MODEL.with(|slot| {
            slot.borrow().unwrap().update(|m| {
                let snapshot = Arc::make_mut(m.git.snapshot.as_mut().unwrap());
                snapshot.value.log = (0..200)
                    .map(|i| GitCommit {
                        oid: format!("{i:040x}"),
                        parents: Vec::new(),
                        author: "Ada".into(),
                        committed_at: 0,
                        subject: format!("commit {i}"),
                    })
                    .collect();
                m.git.log_has_older = true;
                m.git.loading = false;
            })
        })
    });
    INTENTS.with(|slot| slot.borrow_mut().clear());
    let scroll_payload = EventPayload::Map(vec![
        (
            "offset",
            nsh_core::PayloadValue::Point(nsh_core::Point::new(Points(0.0), Points(8000.0))),
        ),
        (
            "contentSize",
            nsh_core::PayloadValue::Size(Size::new(Points(300.0), Points(8800.0))),
        ),
        (
            "size",
            nsh_core::PayloadValue::Size(Size::new(Points(300.0), Points(600.0))),
        ),
        ("zoomScale", nsh_core::PayloadValue::Number(1.0)),
    ]);
    assert!(
        ui.core
            .component_event(list_id, EventKind::Scroll, &scroll_payload)
    );
    ui.commit();
    INTENTS.with(|slot| {
        let intents = slot.borrow();
        assert_eq!(intents.len(), 1);
        assert!(matches!(
            intents[0].action,
            GitAction::Log(GitLogPage::Older {
                skip: 200,
                count: LOG_PAGE
            })
        ));
    });
}

#[test]
fn mounted_history_keeps_both_lines_and_head_inside_a_narrow_row() {
    let mut ui = Mounted::new();
    ui.update(|| {
        MODEL.with(|slot| {
            slot.borrow().unwrap().update(|m| {
                let snapshot = Arc::make_mut(m.git.snapshot.as_mut().unwrap());
                snapshot.value.log[0].subject =
                    "history subject with a very long suffix ".repeat(6);
            });
        })
    });
    let log_tab = ui.target("Log");
    ui.press(log_tab);
    ui.core
        .set_viewport(Size::new(Points(305.0), Points(700.0)));
    ui.commit();
    let id = ui
        .labels
        .iter()
        .find(|(_, label)| label.contains("abcdef1234567890 · history subject"))
        .expect("full title remains accessible")
        .0;
    let row = ui.core.measure(*id).expect("history button layout");
    let subject = ui.text_bounds("history subject");
    let badge = ui.text_bounds("HEAD");
    let metadata = ui.text_bounds("Ada Lovelace");
    for content in [subject, badge, metadata] {
        assert!(content.page.x.0 > row.page.x.0 + RAIL_DOT);
        assert!(
            content.page.x.0 + content.frame.size.width.0
                <= row.page.x.0 + row.frame.size.width.0 + 1.0
        );
        assert!(content.page.y.0 >= row.page.y.0);
        assert!(
            content.page.y.0 + content.frame.size.height.0
                <= row.page.y.0 + row.frame.size.height.0 + 1.0
        );
    }
    assert!(badge.page.x.0 >= subject.page.x.0 + subject.frame.size.width.0 - 1.0);
    assert!(metadata.page.y.0 > subject.page.y.0);
}

#[test]
fn mounted_group_title_sits_next_to_its_disclosure_icon() {
    let ui = Mounted::new();
    let group = ui
        .core
        .measure(ui.target("Unstaged (2)"))
        .expect("group layout");
    let title = ui.text_bounds("Unstaged (2)");
    assert!(title.page.x.0 >= group.page.x.0 + dimension::COMPACT_ICON);
    let center = |measurement: nsh_core::Measurement| {
        measurement.page.y.0 + measurement.frame.size.height.0 / 2.0
    };
    assert!((center(group) - center(title)).abs() <= 1.0);
}

#[test]
fn overview_loading_only_appears_before_the_first_status() {
    let mut ui = Mounted::new();
    ui.update(|| {
        MODEL.with(|slot| {
            slot.borrow().unwrap().update(|m| {
                m.git.overview_pending = true;
            })
        })
    });
    assert!(!ui.has("Reading Git status"));
    ui.update(|| {
        MODEL.with(|slot| {
            slot.borrow().unwrap().update(|m| {
                m.git.overview = None;
            })
        })
    });
    assert!(ui.has("Reading Git status"));
    assert!(!ui.has("No Git changes"));
}

#[test]
fn mounted_groups_refresh_pins_states_and_locale_are_reactive() {
    let mut ui = Mounted::new();
    // The branch is the title bar's job now; the pane draws the tree it owns.
    for text in [
        "Local only",
        "Conflicts (1)",
        "Unstaged (2)",
        "Staged (1)",
        "src",
        "a.rs",
    ] {
        assert!(ui.has(text), "{text}");
    }
    for label in ["Stage file", "Unstage file", "Commit…"] {
        assert!(!ui.labels.values().any(|s| s == label));
    }
    let refresh = ui.target("Refresh");
    ui.press(refresh);
    INTENTS.with(|slot| {
        let intents = slot.borrow();
        assert_eq!(intents.len(), 1);
        assert_eq!(intents[0].generation, 7);
        assert!(matches!(intents[0].action, GitAction::Observe));
    });
    ui.update(|| MODEL.with(|slot| slot.borrow().unwrap().update(|m| m.blocked = true)));
    ui.press(refresh);
    INTENTS.with(|slot| assert_eq!(slot.borrow().len(), 1));
    ui.update(|| {
        MODEL.with(|slot| {
            slot.borrow().unwrap().update(|m| {
                m.blocked = false;
                m.git.loading = true;
            })
        })
    });
    assert!(!ui.has("Reading Git status"));
    ui.press(refresh);
    INTENTS.with(|slot| assert_eq!(slot.borrow().len(), 1));
    ui.update(|| {
        MODEL.with(|slot| {
            slot.borrow().unwrap().update(|m| {
                m.git.loading = false;
                m.git.error = Some("refresh failed".into());
            })
        })
    });
    assert!(!ui.has("Status is out of date"));
    FEEDBACK.with(|slot| {
        assert!(
            slot.borrow()
                .contains(&octarium_i18n::message::UiText::verbatim("refresh failed"))
        )
    });
    ui.update(|| {
        MODEL.with(|slot| {
            slot.borrow().unwrap().update(|m| {
                m.git.error = None;
                if let Some(overview) = m.git.overview.as_mut()
                    && let octarium_api::observe::resources::GitOverview::Repository {
                        status, ..
                    } = Arc::make_mut(overview)
                {
                    status.paths.clear();
                }
            })
        })
    });
    assert!(ui.has("No Git changes in this folder"));
    assert!(!ui.has("Staged (1)"));
    ui.update(|| {
        COPY.with(|slot| {
            slot.borrow()
                .unwrap()
                .update(|i18n| i18n.borrow_mut().set_locale(SupportedLocale::ZhCn))
        })
    });
    assert!(!ui.has("Local only"));
}

#[test]
fn mounted_status_group_virtualizes_past_200_paths_without_limit_notice() {
    let mut ui = Mounted::new();
    ui.update(|| {
        MODEL.with(|slot| {
            slot.borrow().unwrap().update(|m| {
                let paths = (0..220)
                    .map(|i| {
                        path(
                            &format!("dir/file_{i:03}.rs"),
                            GitChange::Unchanged,
                            GitChange::Modified,
                        )
                    })
                    .collect();
                if let Some(overview) = m.git.overview.as_mut()
                    && let octarium_api::observe::resources::GitOverview::Repository {
                        status, ..
                    } = Arc::make_mut(overview)
                {
                    status.paths = paths;
                }
            })
        })
    });
    assert!(ui.has("Unstaged (220)"));
    assert!(!ui.has("First 200 paths"));
}

#[test]
fn absent_root_offers_creation_and_dispatches_an_init_intent() {
    let mut ui = Mounted::new();
    ui.update(|| {
        MODEL.with(|slot| {
            slot.borrow().unwrap().update(|m| {
                m.git.snapshot = None;
                m.git.overview = None;
                m.git.presence = GitPresence::Absent;
                m.git.setup = crate::setup::GitSetup::default();
            })
        })
    });
    // The pane explains the state; the window keeps its history and log rows out.
    assert!(ui.has("This folder is not a Git repository"));
    assert!(!ui.has("Commit history"));
    INTENTS.with(|slot| slot.borrow_mut().clear());
    let create = ui.target("Create repository");
    ui.press(create);
    INTENTS.with(|slot| {
        let intents = slot.borrow();
        let intent = intents.last().expect("create dispatches one intent");
        match &intent.action {
            GitAction::Init(request) => {
                assert_eq!(request.initial_branch, "main");
                assert_eq!(request.identity, None);
            }
            _ => panic!("expected an init intent"),
        }
    });
}

#[test]
fn onboarding_offers_a_linked_worktree_only_until_one_exists() {
    let mut ui = Mounted::new();
    ui.update(|| {
        MODEL.with(|slot| {
            slot.borrow().unwrap().update(|m| {
                m.git.presence = GitPresence::Repository;
                m.git.setup.initialized = true;
                m.git.setup.worktree_path = "/tmp/repo-wt".into();
                m.git.setup.worktree_branch = "repo-wt".into();
            })
        })
    });
    assert!(ui.has("Create a linked worktree"));
    INTENTS.with(|slot| slot.borrow_mut().clear());
    let create = ui.target("Create worktree");
    ui.press(create);
    INTENTS.with(|slot| {
        let intents = slot.borrow();
        let intent = intents
            .last()
            .expect("worktree creation dispatches one intent");
        match &intent.action {
            GitAction::Mutate(GitMutation::AddWorktree { path, checkout }) => {
                // The pane derives a sibling destination from the resolved root.
                assert!(path.is_absolute());
                assert!(
                    path.to_string_lossy().ends_with("-wt"),
                    "{path:?} must be a sibling default"
                );
                assert!(matches!(checkout, GitWorktreeCheckout::NewBranch { .. }));
            }
            _ => panic!("expected an add-worktree intent"),
        }
    });
    // Once a linked worktree is listed, the optional card is gone for good.
    ui.update(|| {
        MODEL.with(|slot| {
            slot.borrow().unwrap().update(|m| {
                let snapshot = Arc::make_mut(m.git.snapshot.as_mut().unwrap());
                snapshot.value.worktrees.push(GitWorktree {
                    path: "/tmp/repo-wt".into(),
                    head: None,
                    branch: Some("repo-wt".into()),
                    main: false,
                    bare: false,
                    detached: false,
                    locked: None,
                    prunable: None,
                    exists: true,
                });
            })
        })
    });
    assert!(!ui.has("Create a linked worktree"));
}

#[test]
fn unborn_repository_offers_the_first_commit_and_stages_what_it_shows() {
    let mut ui = Mounted::new();
    ui.update(|| {
        MODEL.with(|slot| {
            slot.borrow().unwrap().update(|m| {
                m.git.presence = GitPresence::Repository;
                m.git.probe = None;
                let overview = Arc::make_mut(m.git.overview.as_mut().unwrap());
                if let octarium_api::observe::resources::GitOverview::Repository {
                    status, ..
                } = overview
                {
                    status.head.oid = None;
                }
                if let Some(snapshot) = m.git.snapshot.as_mut() {
                    Arc::make_mut(snapshot).value.status.head.oid = None;
                }
            })
        })
    });
    assert!(ui.has("First commit"));
    INTENTS.with(|slot| slot.borrow_mut().clear());
    let commit = ui.target("Commit");
    ui.press(commit);
    INTENTS.with(|slot| {
        let intents = slot.borrow();
        let intent = intents.last().expect("commit dispatches one intent");
        match &intent.action {
            GitAction::FirstCommit { paths, message } => {
                assert!(!paths.is_empty(), "the card commits what it lists");
                assert_eq!(message, "Initial commit");
            }
            _ => panic!("expected a first-commit intent"),
        }
    });
}
