use std::collections::HashMap;

use nsh_core::{
    ApproxTextEngine, Core, EventKind, EventPayload, MountItem, NodeId, Size, ViewStyle,
    element::{JsEvent, Root},
};

use super::*;

#[component]
fn Fixture() -> impl IntoElement {
    view().child(panel_menu(
        "ellipsis",
        || "Options".into(),
        || false,
        || false,
        || true,
        || vec![action("check", "Command").into_element()],
    ))
}

#[derive(Default)]
struct TriggerProbe {
    trigger: Option<NodeId>,
    styles: HashMap<NodeId, ViewStyle>,
    expanded: Option<bool>,
}

impl TriggerProbe {
    fn settle(&mut self, core: &mut Core<ApproxTextEngine>) {
        for _ in 0..16 {
            let mut events = Vec::new();
            core.take_events(&mut events);
            for event in events {
                match event {
                    JsEvent::LayoutListener {
                        host,
                        id,
                        listener,
                        frame,
                    } => {
                        core.component_layout(host, id, &listener, frame);
                    }
                    JsEvent::Event(id, kind, payload) => {
                        core.component_event(id, kind, &payload);
                    }
                    _ => {}
                }
            }
            core.run_component_tasks();
            let Some(batch) = core.commit() else { continue };
            for item in batch.items {
                match item {
                    MountItem::ViewProps { id, props }
                        if props.accessibility.label.as_deref() == Some("Options") =>
                    {
                        self.trigger = Some(id);
                        self.expanded = props.accessibility.state.expanded;
                    }
                    MountItem::ViewStyle { id, style } => {
                        self.styles.insert(id, *style);
                    }
                    _ => {}
                }
            }
        }
    }
}

#[test]
fn expanded_trigger_has_its_own_fill_and_restores_selected_fill_on_close() {
    for dark in [false, true] {
        let size = Size::new(px(600.0), px(400.0));
        let mut core = Core::new(ApproxTextEngine, size);
        core.set_environment(nsh_core::element::Environment {
            dark,
            window: size,
            ..Default::default()
        });
        core.set_appearance(if dark {
            nsh_core::platform::Appearance::Dark
        } else {
            nsh_core::platform::Appearance::Light
        });
        core.set_components(nsh_base::registry());
        core.mount_root(&Root::new::<Fixture>(|| ()));
        let mut probe = TriggerProbe::default();
        probe.settle(&mut core);
        let trigger = probe.trigger.unwrap();
        let color = |role| {
            let pair = octarium_ui_theme::design::color(role);
            nsh_core::color::rgb(if dark { pair.dark } else { pair.light }).to_packed()
        };
        for (expanded, role) in [
            (false, ColorRole::Raised),
            (true, ColorRole::Inset),
            (false, ColorRole::Raised),
        ] {
            if probe.expanded != Some(expanded) {
                assert!(core.component_event(trigger, EventKind::Press, &EventPayload::None));
                probe.settle(&mut core);
            }
            assert_eq!(probe.expanded, Some(expanded));
            assert_eq!(probe.styles[&trigger].background_color, color(role));
        }
    }
}
