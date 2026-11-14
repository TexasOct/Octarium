//! Regression for equal-share theme buttons letting long captions paint over peers.
use std::{cell::RefCell, collections::HashMap};

use nsh_core::{ApproxTextEngine, Core, EventKind, EventPayload, MountItem, NodeId, element::Root};
use octarium_domain::settings::locale::SupportedLocale;
use octarium_i18n::I18n;

use super::*;

thread_local! {
    static LOCALE: RefCell<SupportedLocale> = const { RefCell::new(SupportedLocale::EnUs) };
}

fn catalog() -> SyntaxCatalogView {
    SyntaxCatalogView {
        owner: SyntaxOwner(1),
        syntax_revision: 1,
        theme_revision: 1,
        diagnostics: vec![],
        themes: [
            "Catppuccin Frappé",
            "Catppuccin Latte",
            "Catppuccin Macchiato",
            "Catppuccin Mocha",
            "Dracula",
            "GitHub",
            "Nord",
            "One Half Dark",
            "One Half Light",
            "Base16 Ocean Dark",
            "A very long imported syntax theme name for readable selection",
        ]
        .into_iter()
        .enumerate()
        .map(|(id, name)| SyntaxThemeOption {
            id: format!("theme:{id}"),
            name: name.into(),
        })
        .collect(),
    }
}

#[component]
fn Fixture() -> impl IntoElement {
    let panel = SettingsPanel::new(Err("fixture".into()));
    let locale = LOCALE.with(|value| *value.borrow());
    let copy = RefCell::new(I18n::new(locale));
    panel.set_copy(Rc::new(move |id, args| {
        let args = args
            .iter()
            .map(|(key, value)| (*key, octarium_i18n::message::UiValue::Text(value.clone())))
            .collect::<Vec<_>>();
        copy.borrow_mut().tr(id, &args)
    }));
    panel.attach_syntax_resources(
        catalog(),
        SyntaxActions {
            reload: Rc::new(|| Err("fixture".into())),
            import: None,
        },
    );
    panel.choose_syntax_theme(false, Some("theme:2".into()));
    view()
        .flex_col()
        .w_full()
        .child(options(panel.clone(), false))
        .child(options(panel, true))
}

#[derive(Default)]
struct Mounted {
    labels: HashMap<NodeId, String>,
    texts: HashMap<NodeId, String>,
    parents: HashMap<NodeId, NodeId>,
}
impl Mounted {
    fn collect(&mut self, core: &mut Core<ApproxTextEngine>) {
        if let Some(batch) = core.commit() {
            for item in batch.items {
                match item {
                    MountItem::ViewProps { id, props } => {
                        if let Some(label) = props.accessibility.label {
                            self.labels.insert(id, label.to_string());
                        }
                    }
                    MountItem::AccessibilityLabel {
                        id,
                        label: Some(label),
                    } => {
                        self.labels.insert(id, label.to_string());
                    }
                    MountItem::Text { id, text, .. } => {
                        self.texts.insert(id, text.text.clone());
                    }
                    MountItem::Insert { parent, child, .. } => {
                        self.parents.insert(child, parent);
                    }
                    MountItem::Delete { id } => {
                        self.labels.remove(&id);
                        self.texts.remove(&id);
                        self.parents.remove(&id);
                    }
                    _ => {}
                }
            }
        }
    }
    fn check(&self, core: &Core<ApproxTextEngine>, width: f32) {
        let buttons = self.labels.keys().copied().collect::<Vec<_>>();
        assert_eq!(buttons.len(), (catalog().themes.len() + 1) * 2);
        for (at, id) in buttons.iter().enumerate() {
            let button = core.measure(*id).unwrap();
            let x = button.page.x.0;
            let y = button.page.y.0;
            assert!(
                x >= -0.1 && x + button.frame.size.width.0 <= width + 0.1,
                "button {} outside width {width}: {button:?}",
                self.labels[id]
            );
            for child in self
                .texts
                .keys()
                .filter(|child| self.parents.get(child) == Some(id))
            {
                let text = core.measure(*child).unwrap();
                assert!(
                    text.page.x.0 >= x - 0.1
                        && text.page.x.0 + text.frame.size.width.0
                            <= x + button.frame.size.width.0 + 0.1,
                    "caption {:?} escapes {} at {width}: {text:?} in {button:?}",
                    self.texts[child],
                    self.labels[id]
                );
                assert!(
                    text.page.y.0 >= y - 0.1
                        && text.page.y.0 + text.frame.size.height.0
                            <= y + button.frame.size.height.0 + 0.1
                );
            }
            for other in &buttons[at + 1..] {
                let other = core.measure(*other).unwrap();
                let overlap_x = (x + button.frame.size.width.0)
                    .min(other.page.x.0 + other.frame.size.width.0)
                    - x.max(other.page.x.0);
                let overlap_y = (y + button.frame.size.height.0)
                    .min(other.page.y.0 + other.frame.size.height.0)
                    - y.max(other.page.y.0);
                assert!(
                    overlap_x <= 0.1 || overlap_y <= 0.1,
                    "theme buttons overlap at {width}: {button:?}, {other:?}"
                );
            }
        }
        for theme in catalog().themes {
            assert!(
                self.texts
                    .values()
                    .any(|text| text == &theme.name || text == &format!("{} ✓", theme.name)),
                "missing full name {}",
                theme.name
            );
        }
    }
}

#[test]
fn theme_names_remain_contained_and_nonoverlapping_across_resize_and_locales() {
    for (locale, font_scale) in [
        (SupportedLocale::EnUs, 1.0),
        (SupportedLocale::ZhCn, 1.0),
        (SupportedLocale::EnUs, 2.0),
        (SupportedLocale::ZhCn, 2.0),
    ] {
        LOCALE.with(|slot| *slot.borrow_mut() = locale);
        let mut core = Core::new(
            ApproxTextEngine,
            nsh_core::Size::new(Points(720.0), Points(3000.0)),
        );
        core.set_environment(nsh_core::element::Environment {
            font_scale,
            ..Default::default()
        });
        core.set_components(nsh_base::registry());
        core.mount_root(&Root::new::<Fixture>(|| ()));
        let mut mounted = Mounted::default();
        mounted.collect(&mut core);
        let ids = mounted
            .labels
            .keys()
            .copied()
            .collect::<std::collections::HashSet<_>>();
        for width in [720.0, 360.0, 240.0, 720.0] {
            core.set_viewport(nsh_core::Size::new(Points(width), Points(3000.0)));
            mounted.collect(&mut core);
            mounted.check(&core, width);
            assert_eq!(
                mounted
                    .labels
                    .keys()
                    .copied()
                    .collect::<std::collections::HashSet<_>>(),
                ids
            );
        }
        let target = mounted
            .labels
            .iter()
            .find_map(|(id, label)| label.starts_with("Base16 Ocean Dark").then_some(*id))
            .unwrap();
        assert!(core.component_event(target, EventKind::Press, &EventPayload::None));
        mounted.collect(&mut core);
        mounted.check(&core, 720.0);
    }
}
