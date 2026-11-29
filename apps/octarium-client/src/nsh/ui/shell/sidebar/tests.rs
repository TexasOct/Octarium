mod rename;

use std::collections::{HashMap, HashSet};

use nsh_core::{ApproxTextEngine, Core, EventKind, EventPayload, MountItem, NodeId, element::Root};
use octarium_domain::settings::locale::SupportedLocale;

use crate::nsh::{ui::shell::sidebar::*, window::model::Status};

#[component]
fn Fixture() -> impl IntoElement {
    let state = ViewState::fixture_unavailable();
    state.model.update(|m| m.status = Status::Observing);
    let model = state.model;
    let copy = signal_with(
        Rc::new(RefCell::new(octarium_i18n::I18n::new(
            SupportedLocale::EnUs,
        ))),
        SignalEquals::Never,
    );
    view()
        .child(host_pill(state.clone(), copy.read_only()))
        .child(footer(state, signal(false), copy.read_only()))
        .child(
            button()
                .accessibility_label("Fixture opening workspace")
                .on_press(move || model.update(|m| m.status = Status::OpeningWorkspace)),
        )
        .child(
            button()
                .accessibility_label("Fixture server hostname")
                .on_press(move || {
                    model.update(|m| m.server_hostname = Some("remote-machine".into()));
                }),
        )
        .child(
            button()
                .accessibility_label("Fixture absent hostname")
                .on_press(move || model.update(|m| m.server_hostname = None)),
        )
        .child(
            button()
                .accessibility_label("Fixture connection failed")
                .on_press(move || {
                    model.update(|m| m.status = Status::ObservationUnavailable);
                }),
        )
}
#[test]
fn observing_footer_omits_routine_count_but_keeps_reconnect_and_failure() {
    let mut core = Core::new(
        ApproxTextEngine,
        nsh_core::Size::new(Points(280.0), Points(500.0)),
    );
    core.set_components(nsh_base::registry());
    core.mount_root(&Root::new::<Fixture>(|| ()));
    let mut texts = HashMap::<NodeId, String>::new();
    let mut labels = HashSet::new();
    let mut fail = None;
    let mut opening = None;
    let mut hostname = None;
    let mut absent = None;
    for item in core.commit().unwrap().items {
        match item {
            MountItem::Text { id, text, .. } => {
                texts.insert(id, text.text.clone());
            }
            MountItem::ViewProps { id, props } => {
                if let Some(label) = props.accessibility.label {
                    if label.as_ref() == "Fixture connection failed" {
                        fail = Some(id);
                    }
                    if label.as_ref() == "Fixture opening workspace" {
                        opening = Some(id);
                    }
                    if label.as_ref() == "Fixture server hostname" {
                        hostname = Some(id);
                    }
                    if label.as_ref() == "Fixture absent hostname" {
                        absent = Some(id);
                    }
                    labels.insert(label.to_string());
                }
            }
            _ => {}
        }
    }
    assert!(
        !texts
            .values()
            .any(|s| s.contains("Observing") || s.contains("sessions"))
    );
    assert!(labels.contains("Reconnect"));
    assert!(
        !labels.contains("Sessions"),
        "the paused list has no footer entry"
    );
    let mut i18n = octarium_i18n::I18n::new(SupportedLocale::EnUs);
    let unavailable = i18n.tr(MessageId::CoreUnavailable, &[]);
    let hostname_node = *texts
        .iter()
        .find(|(_, text)| **text == unavailable)
        .expect("missing metadata is explicitly unavailable, not the local hostname")
        .0;
    assert!(core.component_event(hostname.unwrap(), EventKind::Press, &EventPayload::None));
    for item in core.commit().unwrap().items {
        if let MountItem::Text { id, text, .. } = item {
            texts.insert(id, text.text.clone());
        }
    }
    assert_eq!(texts[&hostname_node], "remote-machine");
    assert!(core.component_event(opening.unwrap(), EventKind::Press, &EventPayload::None));
    let mut i18n = octarium_i18n::I18n::new(SupportedLocale::EnUs);
    let opening_copy = i18n.render(&Status::OpeningWorkspace.text(0));
    // Observing -> opening changes no sidebar output, so no commit is valid.
    if let Some(commit) = core.commit() {
        assert!(
            !commit.items.into_iter().any(
                |item| matches!(item, MountItem::Text { text, .. } if text.text == opening_copy)
            )
        );
    }
    assert!(core.component_event(fail.unwrap(), EventKind::Press, &EventPayload::None));
    for item in core.commit().unwrap().items {
        if let MountItem::Text { id, text, .. } = item {
            texts.insert(id, text.text.clone());
        }
    }
    let mut i18n = octarium_i18n::I18n::new(SupportedLocale::EnUs);
    let expected = i18n.render(&Status::ObservationUnavailable.text(11));
    assert_eq!(
        texts[&hostname_node], "remote-machine",
        "status does not replace host metadata"
    );
    assert!(
        texts.values().any(|s| s == &expected),
        "non-healthy connection status remains visible: {texts:?}"
    );
    assert!(core.component_event(absent.unwrap(), EventKind::Press, &EventPayload::None));
    for item in core.commit().unwrap().items {
        if let MountItem::Text { id, text, .. } = item {
            texts.insert(id, text.text.clone());
        }
    }
    assert_eq!(texts[&hostname_node], unavailable);
}

#[test]
fn mounted_sidebar_project_drag_animates_sibling_displacement_and_persists_order() {
    use nsh_core::{
        PointerType, TouchEvent, TouchPhase, TouchPoint, TransformKind, TransitionProps, ViewStyle,
        geometry::Point,
    };
    use octarium_domain::workspace::{ProjectId, WorkspaceId};
    use octarium_store::persistence::client_store::{ClientStore, Selector};

    use crate::nsh::{
        ui::shell::layout::Layout,
        window::{model::ProjectRow as RegistryProject, pane::projection::Pane},
    };

    let dir = tempfile::tempdir().unwrap();
    let store = ClientStore::open(dir.path()).unwrap();

    let (mut snapshot, _) = crate::runtime::rename::tests::model();
    let ws_a = snapshot.workspaces.pop().unwrap();
    let p_a = ws_a.project_id.clone();
    let p_b = ProjectId::from_persisted_path(std::path::Path::new("/project-b")).unwrap();
    let p_c = ProjectId::from_persisted_path(std::path::Path::new("/project-c")).unwrap();
    snapshot.projects = vec![
        RegistryProject {
            id: p_a.clone(),
            title: "Project A".into(),
            version: None,
        },
        RegistryProject {
            id: p_b.clone(),
            title: "Project B".into(),
            version: None,
        },
        RegistryProject {
            id: p_c.clone(),
            title: "Project C".into(),
            version: None,
        },
    ];
    let mut ws_b = ws_a.clone();
    ws_b.project_id = p_b.clone();
    ws_b.key.workspace = WorkspaceId::parse("ws-b").unwrap();
    snapshot.workspaces = vec![ws_a, ws_b];
    snapshot.connected = true;
    snapshot.registry_request = Some(snapshot.request);
    let backend = snapshot.registry_service.as_ref().unwrap().backend.clone();

    thread_local! {
        static MOUNT_INPUT: RefCell<Option<(ClientStore, crate::runtime::snapshot::Snapshot)>> =
            const { RefCell::new(None) };
    }
    MOUNT_INPUT.with(|slot| *slot.borrow_mut() = Some((store.clone(), snapshot)));

    #[component]
    fn SidebarFixture() -> impl IntoElement {
        let (store, snapshot) = MOUNT_INPUT.with(|slot| slot.borrow_mut().take().unwrap());
        let state = ViewState::fixture_unavailable();
        let _ = state.presentation.set(store);
        state.model.set(snapshot.into());
        let pane = Pane::new(&state.for_leaf(0));
        let layout = Layout::new(&state, &pane);
        let copy = signal_with(
            Rc::new(RefCell::new(octarium_i18n::I18n::new(
                SupportedLocale::EnUs,
            ))),
            SignalEquals::Never,
        );
        navigation(state, layout, signal(false), copy.read_only())
    }

    let mut core = Core::new(
        ApproxTextEngine,
        nsh_core::Size::new(Points(280.0), Points(600.0)),
    );
    core.set_tree_order_tracking(true);
    core.set_components(nsh_base::registry());
    core.mount_root(&Root::new::<SidebarFixture>(|| ()));

    struct MountState {
        parents: HashMap<NodeId, NodeId>,
        labels: HashMap<String, NodeId>,
        markers: HashMap<String, NodeId>,
        view_styles: HashMap<NodeId, ViewStyle>,
        tree_order: Vec<NodeId>,
    }
    impl MountState {
        fn apply(&mut self, batch: nsh_core::MountBatch) {
            for item in batch.items {
                match item {
                    MountItem::Insert { parent, child, .. } => {
                        self.parents.insert(child, parent);
                    }
                    MountItem::Remove { id } => {
                        self.parents.remove(&id);
                    }
                    MountItem::ViewProps { id, props } => {
                        if let Some(label) = props.accessibility.label {
                            self.labels.insert(label.to_string(), id);
                        }
                        if let Some(marker) = props.test_id {
                            self.markers.insert(marker.to_string(), id);
                        }
                    }
                    MountItem::ViewStyle { id, style } => {
                        self.view_styles.insert(id, *style);
                    }
                    MountItem::TreeOrder(order) => {
                        self.tree_order = order;
                    }
                    _ => {}
                }
            }
        }
        fn ancestors(&self, mut node: NodeId) -> Vec<NodeId> {
            let mut chain = vec![node];
            while let Some(&p) = self.parents.get(&node) {
                chain.push(p);
                node = p;
            }
            chain
        }
        fn translate_y(&self, node: NodeId) -> f32 {
            self.view_styles[&node]
                .transform
                .ops()
                .iter()
                .find(|op| op.kind == TransformKind::TranslateY)
                .map_or(0.0, |op| op.value)
        }
    }

    let mut mounted = MountState {
        parents: HashMap::new(),
        labels: HashMap::new(),
        markers: HashMap::new(),
        view_styles: HashMap::new(),
        tree_order: Vec::new(),
    };
    if let Some(batch) = core.commit() {
        mounted.apply(batch);
    }

    let btn_a = mounted.labels["Collapse project Project A"];
    let btn_b = mounted.labels["Collapse project Project B"];
    let btn_c = mounted.labels["Collapse project Project C"];

    // Find the shared list parent and each project's `row_wrapper` child inside it.
    let chain_a = mounted.ancestors(btn_a);
    let chain_b = mounted.ancestors(btn_b);
    let chain_c = mounted.ancestors(btn_c);
    let row_wrapper_in = |chain: &[NodeId], list_parent: NodeId| -> NodeId {
        chain
            .windows(2)
            .find(|w| w[1] == list_parent)
            .map(|w| w[0])
            .unwrap()
    };
    let list_parent = *chain_a
        .iter()
        .find(|id| chain_b.contains(id) && chain_c.contains(id))
        .expect("shared list container");
    let wrap_a = row_wrapper_in(&chain_a, list_parent);
    let wrap_b = row_wrapper_in(&chain_b, list_parent);
    let wrap_c = row_wrapper_in(&chain_c, list_parent);

    // Measure actual laid-out frames in Core.
    let m_a = core.measure(wrap_a).unwrap();
    let host = core
        .measure(mounted.markers["sidebar-host-trigger"])
        .unwrap();
    let switcher = core
        .measure(mounted.markers["sidebar-view-switcher"])
        .unwrap();
    assert!((host.page.x.0 - switcher.page.x.0).abs() < 0.5);
    assert!((host.page.x.0 - m_a.page.x.0).abs() < 0.5);

    let height = presentation::TOOLBAR_HEIGHT;
    assert_eq!(host.frame.size.height.0, height);
    assert_eq!(switcher.frame.size.height.0, height);
    let measure_button = |label: &str| core.measure(mounted.labels[label]).unwrap();
    let refresh = measure_button("Reconnect");
    let add = measure_button("Add a project folder");
    let create = measure_button("New workspace");
    for button in [&refresh, &add, &create] {
        assert_eq!(button.frame.size.height.0, height);
    }
    assert!((add.page.y.0 - switcher.page.y.0).abs() < 0.5);
    assert!((create.page.y.0 - switcher.page.y.0).abs() < 0.5);
    assert!(
        (refresh.page.x.0 + refresh.frame.size.width.0
            - create.page.x.0
            - create.frame.size.width.0)
            .abs()
            < 0.5
    );

    let m_b = core.measure(wrap_b).unwrap();
    let m_c = core.measure(wrap_c).unwrap();
    let start_y = m_a.page.y.0 + m_a.frame.size.height.0 * 0.5;
    let target_y = m_b.page.y.0 + (m_c.page.y.0 - m_b.page.y.0) * 0.75;
    let x = m_a.page.x.0 + 40.0;

    let dispatch_touch = |core: &mut Core<ApproxTextEngine>, phase: TouchPhase, y: f32, t: f64| {
        let path = if phase == TouchPhase::Start {
            chain_a.clone()
        } else {
            Vec::new()
        };
        let payload = EventPayload::Touch(Box::new(TouchEvent {
            phase,
            timestamp: t,
            modifiers: Default::default(),
            activated: None,
            points: vec![TouchPoint {
                id: 1,
                target: btn_a,
                path,
                page: Point::new(px(x), px(y)),
                location: Point::new(px(40.0), px(10.0)),
                changed: true,
                pointer_type: PointerType::Mouse,
                pressure: 0.5,
                tilt_x: 0.0,
                tilt_y: 0.0,
                coalesced: Vec::new(),
                eraser: false,
                barrel: false,
            }],
        }));
        core.component_event(chain_a[chain_a.len() - 1], EventKind::Touch, &payload);
    };

    let pump = |core: &mut Core<ApproxTextEngine>, mounted: &mut MountState| {
        for _ in 0..4 {
            core.run_component_tasks();
            if let Some(batch) = core.commit() {
                mounted.apply(batch);
            }
        }
    };

    // Start touch -> move by +8pt to claim touches -> move past Project B midpoint.
    dispatch_touch(&mut core, TouchPhase::Start, start_y, 0.0);
    pump(&mut core, &mut mounted);
    dispatch_touch(&mut core, TouchPhase::Move, start_y + 8.0, 16.0);
    pump(&mut core, &mut mounted);
    dispatch_touch(&mut core, TouchPhase::Move, target_y, 32.0);
    pump(&mut core, &mut mounted);

    // Dragged Project A follows pointer without transform transition lag.
    assert!(
        mounted.translate_y(wrap_a) > 20.0,
        "dragged project should track pointer downward"
    );
    assert!(
        mounted.view_styles[&wrap_a].transition.is_none(),
        "dragged project must track 1:1 without transition lag"
    );

    // Project B smoothly makes room upward ("让位") with a transform spring transition!
    let expected_shift = -(m_b.page.y.0 - m_a.page.y.0);
    assert!(
        (mounted.translate_y(wrap_b) - expected_shift).abs() < 0.5,
        "Project B should displace by -stride(A) ({expected_shift}), got {}",
        mounted.translate_y(wrap_b)
    );
    assert!(
        mounted.view_styles[&wrap_b]
            .transition
            .is_some_and(|t| t.properties.has(TransitionProps::TRANSFORM)),
        "displaced sibling must animate with transform transition"
    );
    assert_eq!(mounted.translate_y(wrap_c), 0.0);

    // Release -> commits reorder [B, A, C] to ClientStore and reorders Core tree.
    dispatch_touch(&mut core, TouchPhase::End, target_y, 48.0);
    pump(&mut core, &mut mounted);

    assert_eq!(
        store.read(&Selector::project_order(backend)).value.projects,
        vec![p_b, p_a, p_c]
    );
    let pos_a = mounted
        .tree_order
        .iter()
        .position(|id| *id == wrap_a)
        .unwrap();
    let pos_b = mounted
        .tree_order
        .iter()
        .position(|id| *id == wrap_b)
        .unwrap();
    let pos_c = mounted
        .tree_order
        .iter()
        .position(|id| *id == wrap_c)
        .unwrap();
    assert!(
        pos_b < pos_a && pos_a < pos_c,
        "rendered project order should be [B, A, C], got positions B={pos_b}, A={pos_a}, C={pos_c}"
    );
}
