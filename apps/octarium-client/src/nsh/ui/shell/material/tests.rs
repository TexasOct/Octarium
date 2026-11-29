use nsh_core::{
    Points, Size,
    desktop::WindowState,
    element::{Environment, Root},
    platform::{Idiom, Os},
};
use octarium_ui_theme::style::{self, ModernStyled, SurfaceRole, material as tokens};

use super::*;
use crate::nsh::ui::shell::menu::tests::MenuHarness;

#[test]
fn only_known_windowed_modes_enable_material() {
    for (mode, expected) in [
        (None, false),
        (Some(WindowMode::Normal), true),
        (Some(WindowMode::Maximized), true),
        (Some(WindowMode::FullScreen), false),
    ] {
        assert_eq!(material_enabled(mode, false, true), expected);
        assert!(!material_enabled(mode, true, true));
        assert!(!material_enabled(mode, false, false));
    }
}

#[test]
fn material_attributes_do_not_change_titlebar_or_window_geometry() {
    for enabled in [false, true] {
        let attributes = attributes(enabled);
        assert_eq!(attributes.names().len(), 2);
        assert_eq!(attributes.transparent, Some(enabled));
        assert_eq!(
            attributes.backdrop,
            Some(if enabled {
                Backdrop::Window
            } else {
                Backdrop::None
            })
        );
        assert!(attributes.title_bar.is_none());
        assert!(attributes.frame.is_none());
    }
}

#[component]
fn MaterialFixture() -> impl IntoElement {
    let reduce = signal(true);
    let preferences = signal(MaterialPreferences::default());
    let live = computed(move || preferences.get());
    let enabled = install(reduce.read_only(), live);
    style::install_surface_mode(
        computed(move || {
            if enabled.get() {
                SurfaceMode::Vibrancy
            } else {
                SurfaceMode::Solid
            }
        }),
        computed(move || live.get().intensity),
    );
    view()
        .relative()
        .w_full()
        .h_full()
        .p_safe_area()
        .child(
            view()
                .absolute()
                .inset_0()
                .bg(style::surface_fill(SurfaceRole::Shell))
                .optional_label(Some("Shell material".into())),
        )
        .child(
            octarium_ui_surface::dock::frame(computed(|| false))
                .bg(style::surface_fill(SurfaceRole::Canvas))
                .optional_label(Some("Workspace material".into())),
        )
        .child(
            view()
                .flex_1()
                .modern_card()
                .optional_label(Some("Card material".into())),
        )
        .children([0, 37, 72, 88, 100].map(|percent| {
            view()
                .optional_label(Some(format!("{percent}% frosting").into()))
                .on_press(move || {
                    preferences.update(|value| {
                        value.intensity =
                            octarium_domain::settings::material::MaterialIntensity::new(percent)
                                .unwrap();
                    })
                })
        }))
        .child(
            view()
                .optional_label(Some("Toggle material".into()))
                .on_press(move || preferences.update(|value| value.enabled = !value.enabled)),
        )
        .child(
            view()
                .optional_label(Some("Allow transparency".into()))
                .on_press(move || reduce.set(false)),
        )
        .child(
            view()
                .optional_label(Some("Reduce transparency".into()))
                .on_press(move || reduce.set(true)),
        )
}

fn environment(mode: WindowMode, dark: bool) -> Environment {
    let mut state = WindowState::default();
    state.mode = mode;
    let mut env = Environment {
        window: Size::new(px(1200.0), px(800.0)),
        window_state: Some(state),
        os: Os::MacOs,
        idiom: Idiom::Desktop,
        dark,
        ..Default::default()
    };
    env.safe_area.top = px(24.0);
    env
}

#[test]
fn shell_follows_intensity_while_canvas_keeps_its_contrast_floor() {
    use octarium_domain::settings::material::MaterialIntensity;
    let mut app = MenuHarness::new(&Root::new::<MaterialFixture>(|| ()), 1200.0, 800.0);
    let shell = app.labels["Shell material"];
    let content = app.labels["Card material"];
    let alpha = |app: &MenuHarness| app.styles[&shell].background_color.0 & 0xff;
    for dark in [false, true] {
        app.core
            .set_environment(environment(WindowMode::Normal, dark));
        app.settle();
        app.press("Allow transparency");
        for percent in [0, 37, 72, 88, 100] {
            let intensity = MaterialIntensity::new(percent).unwrap();
            app.press(&format!("{percent}% frosting"));
            let workspace_alpha = |app: &MenuHarness| {
                app.styles[&app.labels["Workspace material"]]
                    .background_color
                    .0
                    & 0xff
            };
            // The harness's appearance can be overridden by its theme owner.
            // Test the mode transition here; the token test checks each appearance.
            let expected_workspace = workspace_alpha(&app);
            assert!([214, 224].contains(&expected_workspace));
            let expected =
                (tokens::shell_opacity(tokens::shell_tint(intensity)) * 255.0).round() as u32;
            assert_eq!(alpha(&app), expected);
            app.press("Toggle material");
            assert_eq!(alpha(&app), 255);
            app.press("Toggle material");
            assert_eq!(workspace_alpha(&app), expected_workspace);
            assert_eq!(alpha(&app), expected, "toggle retains intensity");
            app.press("Reduce transparency");
            assert_eq!(alpha(&app), 255);
            assert_eq!(workspace_alpha(&app), 255);
            app.press("Allow transparency");
            assert_eq!(alpha(&app), expected, "accessibility retains intensity");
            app.core
                .set_environment(environment(WindowMode::FullScreen, dark));
            app.settle();
            assert_eq!(alpha(&app), 255);
            app.core
                .set_environment(environment(WindowMode::Normal, dark));
            app.settle();
            assert_eq!(workspace_alpha(&app), expected_workspace);
            assert_eq!(alpha(&app), expected, "full screen retains intensity");
            assert_eq!(app.labels["Shell material"], shell);
            assert_eq!(app.labels["Card material"], content);
            assert!((7..=9).contains(&(app.styles[&content].background_color.0 & 0xff)));
        }
        app.press("Toggle material");
        app.core
            .set_environment(environment(WindowMode::FullScreen, dark));
        app.settle();
        app.core
            .set_environment(environment(WindowMode::Normal, dark));
        app.settle();
        assert_eq!(alpha(&app), 255, "leaving full screen cannot override off");
        app.press("Toggle material");
    }
}

#[test]
fn fullscreen_and_accessibility_restore_solid_without_remounting_content() {
    let mut app = MenuHarness::new(&Root::new::<MaterialFixture>(|| ()), 1200.0, 800.0);
    let shell = app.labels["Shell material"];
    let content = app.labels["Card material"];
    let alpha = |app: &MenuHarness| app.styles[&shell].background_color.0 & 0xff;
    assert_eq!(
        alpha(&app),
        255,
        "unknown window/accessibility starts solid"
    );

    for dark in [false, true] {
        app.core
            .set_environment(environment(WindowMode::Normal, dark));
        app.settle();
        app.press("Reduce transparency");
        assert_eq!(alpha(&app), 255);
        app.press("Allow transparency");
        assert_eq!(alpha(&app), (tokens::SHELL_TINT * 255.0).round() as u32);

        app.core
            .set_environment(environment(WindowMode::FullScreen, dark));
        app.settle();
        assert_eq!(
            alpha(&app),
            255,
            "full-screen Space must have a solid shell"
        );
        // Accessibility changes must not re-enable material inside full screen.
        app.press("Reduce transparency");
        app.press("Allow transparency");
        assert_eq!(alpha(&app), 255);

        app.core
            .set_environment(environment(WindowMode::Normal, dark));
        app.settle();
        assert_eq!(alpha(&app), (tokens::SHELL_TINT * 255.0).round() as u32);
        app.press("Reduce transparency");
        assert_eq!(alpha(&app), 255);
        assert_eq!(app.labels["Shell material"], shell);
        assert_eq!(app.labels["Card material"], content);
        assert_eq!(app.styles[&content].background_color.0 & 0xff, 255);

        let frame = app.frames[&shell];
        assert_eq!(frame.origin.x, Points::ZERO);
        assert_eq!(frame.origin.y, Points::ZERO);
        assert_eq!(frame.size, Size::new(px(1200.0), px(800.0)));
    }
}
