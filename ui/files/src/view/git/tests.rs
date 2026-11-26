use std::{collections::HashMap, sync::Arc, time::SystemTime};

use nsh_core::{ApproxTextEngine, Core, EventKind, EventPayload, MountItem, NodeId, element::Root};
use octarium_api::{BackendId, ServiceId, WorkspaceKey, git::*};
use octarium_domain::{settings::locale::SupportedLocale, workspace::WorkspaceId};

use super::*;
use crate::browser::FilesView;

mod authority;

#[derive(Clone, PartialEq)]
struct Model {
    git: GitView,
    files: FilesView,
    blocked: bool,
}
impl FilesModel for Model {
    fn request(&self) -> u64 {
        1
    }
    fn connected(&self) -> bool {
        true
    }
    fn selected(&self) -> Option<&WorkspaceKey> {
        self.git.scope.as_ref().map(|s| &s.workspace)
    }
    fn files(&self) -> &FilesView {
        &self.files
    }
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
        files: FilesView::default(),
        blocked: false,
    }
}
thread_local! {
    static MODEL: RefCell<Option<Signal<Model>>> = const { RefCell::new(None) };
    static COPY: RefCell<Option<Signal<Rc<RefCell<I18n>>>>> = const { RefCell::new(None) };
    static STEP: RefCell<Option<Box<dyn FnOnce()>>> = const { RefCell::new(None) };
    static FEEDBACK: RefCell<Vec<octarium_i18n::message::UiText>> = const { RefCell::new(Vec::new()) };
    static INTENTS: RefCell<Vec<GitIntent>> = const { RefCell::new(Vec::new()) };
}
#[component]
fn Fixture() -> impl IntoElement {
    provide_context(super::super::FilesFeedback(Rc::new(|message, _level| {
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
        Ok(())
    });
    let mut pages = octarium_ui_surface::Registry::default();
    let blocked = computed(move || model.with(|m| m.blocked));
    let visible = computed(|| true);
    pages
        .register_drawer(move || GitDrawerPage {
            model,
            submit: submit.clone(),
            blocked,
            visible,
            copy: copy.read_only(),
        })
        .unwrap();
    let drawer = octarium_ui_surface::Surface::Drawer;
    assert_eq!(pages.descriptor(drawer, GIT_DRAWER.id), Some(GIT_DRAWER));
    view()
        .flex_col()
        .w_full()
        .h_full()
        .child(pages.mount(drawer, GIT_DRAWER.id).unwrap())
        .child(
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
struct Mounted {
    core: Core<ApproxTextEngine>,
    labels: HashMap<NodeId, String>,
    texts: HashMap<NodeId, String>,
    vertical_scrolls: Vec<NodeId>,
}
impl Mounted {
    fn new() -> Self {
        INTENTS.with(|slot| slot.borrow_mut().clear());
        FEEDBACK.with(|slot| slot.borrow_mut().clear());
        let mut core = Core::new(
            ApproxTextEngine,
            nsh_core::Size::new(Points(800.0), Points(700.0)),
        );
        core.set_components(nsh_base::registry());
        core.mount_root(&Root::new::<Fixture>(|| ()));
        let mut ui = Self {
            core,
            labels: HashMap::new(),
            texts: HashMap::new(),
            vertical_scrolls: Vec::new(),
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
                    MountItem::Delete { id } => {
                        self.labels.remove(&id);
                        self.texts.remove(&id);
                        self.vertical_scrolls.retain(|scroll| *scroll != id);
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
            .find(|(_, value)| value.contains(text))
            .unwrap_or_else(|| panic!("missing text {text}"))
            .0;
        self.core.measure(*id).expect("text layout")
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
fn mounted_split_gives_changes_and_history_separate_resizable_viewports() {
    let mut ui = Mounted::new();
    let grip = ui.target("Resize tile");
    let viewports = |ui: &Mounted| {
        let mut bounds = ui
            .vertical_scrolls
            .iter()
            .map(|id| {
                let measured = ui.core.measure(*id).expect("scroll viewport");
                (measured.page.y.0, measured.frame.size.height.0)
            })
            .collect::<Vec<_>>();
        bounds.sort_by(|a, b| a.0.total_cmp(&b.0));
        assert_eq!(bounds.len(), 2, "one vertical viewport per panel");
        (bounds[0], bounds[1])
    };
    let ((top, changes), (bottom, history)) = viewports(&ui);
    let divider = ui.core.measure(grip).expect("divider geometry");
    assert!(changes > 0.0 && history > 0.0);
    assert!(
        (top + changes + dimension::RESIZE_HANDLE - bottom).abs() <= 1.0,
        "only the divider separates the panels: {top} + {changes} vs {bottom}"
    );
    assert!(divider.frame.size.height.0 > 0.0);
    assert!((divider.page.y.0 - (top + changes)).abs() <= 1.0);
    assert!((divider.page.y.0 + divider.frame.size.height.0 - bottom).abs() <= 1.0);
    assert!(ui.core.component_event(
        grip,
        EventKind::AccessibilityAction,
        &EventPayload::Map(vec![(
            "actionName",
            nsh_core::PayloadValue::Str("increment".into())
        )]),
    ));
    ui.commit();
    let ((_, resized_changes), (_, resized_history)) = viewports(&ui);
    assert!(resized_changes > changes, "upper viewport must grow");
    assert!(
        resized_history < history,
        "lower viewport must give up the same space"
    );
    assert!((resized_changes + resized_history - changes - history).abs() <= 1.0);

    ui.core
        .set_viewport(Size::new(Points(300.0), Points(250.0)));
    ui.commit();
    let ((top, changes), (bottom, history)) = viewports(&ui);
    assert!(changes >= 75.0 && history >= 75.0, "{changes}, {history}");
    assert!((changes - history).abs() <= 1.0);
    assert!((top + changes + dimension::RESIZE_HANDLE - bottom).abs() <= 1.0);
    assert!(bottom + history <= 250.0);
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
        "saved files",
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
fn absent_root_offers_creation_and_dispatches_an_init_intent() {
    let mut ui = Mounted::new();
    ui.update(|| {
        MODEL.with(|slot| {
            slot.borrow().unwrap().update(|m| {
                m.git.snapshot = None;
                m.git.overview = None;
                m.git.presence = GitPresence::Absent;
                m.git.setup = crate::git::setup::GitSetup::default();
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
