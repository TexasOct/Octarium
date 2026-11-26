//! One native BehindWindow material, with separate shell and workspace tint coverage.
//! Full screen, unknown window state and Reduce Transparency use a solid shell.

use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

use nsh_core::{
    desktop::{Backdrop, WindowAttributes, WindowMode},
    element::{desktop as window, run_on_main_thread, timer},
    prelude::*,
};
use octarium_domain::settings::material::MaterialPreferences;
use octarium_ui_theme::style::{self, ColorRole, material as tokens};

#[cfg(target_os = "macos")]
const APPKIT_BACKDROP_ID: &str = "octarium.window.backdrop";

#[cfg(target_os = "macos")]
fn material_debug() -> bool {
    std::env::var_os("OCTARIUM_MATERIAL_DEBUG").is_some()
}

/// Clears a backing layer's own fill so the window's backdrop shows through.
#[cfg(target_os = "macos")]
fn clear_layer_background(view: &nsh_platform_macos::objc2_app_kit::NSView) {
    // `CALayer.backgroundColor` is a `CGColorRef`; NULL clears the fill.
    if let Some(layer) = view.layer() {
        layer.setBackgroundColor(None);
    }
}

/// Whether `window` is (or derives from) NSH's declared-window class.
#[cfg(target_os = "macos")]
fn is_nsh_window(window: &nsh_platform_macos::objc2_app_kit::NSWindow) -> bool {
    use nsh_platform_macos::objc2::{msg_send, runtime::AnyClass};
    let Some(class) = AnyClass::get(c"NshWindow") else {
        return false;
    };
    // SAFETY: `isKindOfClass:` takes any class object; both outlive the call.
    unsafe { msg_send![window, isKindOfClass: class] }
}

/// Applies the AppKit half of the window material.
///
/// `nsh-platform-macos` 0.7.0 borrows `surface.windows` while applying a declared
/// window's attributes, so its own `NSVisualEffectView` lookup always fails for
/// `desktop::window()`s. This owns the equivalent natively and keeps the window,
/// its theme frame and its content layers see-through while the material is on.
#[cfg(target_os = "macos")]
fn sync_appkit_backdrop(enabled: bool) {
    use nsh_platform_macos::{
        objc2::{MainThreadMarker, MainThreadOnly, rc::Retained},
        objc2_app_kit::{
            NSApplication, NSAutoresizingMaskOptions, NSColor, NSUserInterfaceItemIdentification,
            NSView, NSVisualEffectBlendingMode, NSVisualEffectMaterial, NSVisualEffectState,
            NSVisualEffectView, NSWindowOrderingMode,
        },
        objc2_foundation::NSString,
    };

    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let debug = material_debug();
    let app = NSApplication::sharedApplication(mtm);
    let mut patched = 0;
    for window in app.windows().iter() {
        // Only NSH's own declared windows; a GPUI or panel window keeps its host's look.
        // AppKit mirrors NSH's class behind a KVO subclass, so ask about the
        // family rather than the exact runtime name.
        if !is_nsh_window(&window) {
            continue;
        }
        let Some(content_view) = window.contentView() else {
            continue;
        };
        let mut ours: Option<Retained<NSView>> = None;
        let mut extra: Vec<Retained<NSView>> = Vec::new();
        let mut external = false;
        for subview in content_view.subviews().iter() {
            if subview.downcast_ref::<NSVisualEffectView>().is_some() {
                let mine = subview
                    .identifier()
                    .is_some_and(|id| id.to_string() == APPKIT_BACKDROP_ID);
                if !mine {
                    external = true;
                } else if ours.is_some() {
                    extra.push(subview);
                } else {
                    ours = Some(subview);
                }
            }
        }
        for duplicate in extra {
            duplicate.removeFromSuperview();
        }
        if external && let Some(mine) = ours.take() {
            // NSH mounted its own material; a second one would double the blur.
            mine.removeFromSuperview();
        }
        if enabled {
            window.setOpaque(false);
            window.setBackgroundColor(Some(&NSColor::clearColor()));
            clear_layer_background(&content_view);
            // SAFETY: reading the theme frame AppKit gave this content view.
            if let Some(theme) = unsafe { content_view.superview() } {
                clear_layer_background(&theme);
            }
            if !external {
                let effect = ours.unwrap_or_else(|| {
                    let effect = NSVisualEffectView::initWithFrame(
                        NSVisualEffectView::alloc(mtm),
                        content_view.bounds(),
                    );
                    effect.setAutoresizingMask(
                        NSAutoresizingMaskOptions::ViewWidthSizable
                            | NSAutoresizingMaskOptions::ViewHeightSizable,
                    );
                    effect.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
                    effect.setMaterial(NSVisualEffectMaterial::WindowBackground);
                    effect.setState(NSVisualEffectState::FollowsWindowActiveState);
                    effect.setIdentifier(Some(&NSString::from_str(APPKIT_BACKDROP_ID)));
                    Retained::from(&*effect as &NSView)
                });
                // SAFETY: reading the host AppKit put this effect view in, if any.
                if unsafe { effect.superview() }.is_none() {
                    content_view.addSubview(&effect);
                }
                effect.setFrame(content_view.bounds());
                // Keep the material under every NSH view on each pass.
                if let Some(first) = content_view.subviews().iter().next()
                    && !std::ptr::eq(&*first, &*effect)
                {
                    content_view.addSubview_positioned_relativeTo(
                        &effect,
                        NSWindowOrderingMode::Below,
                        Some(&*first),
                    );
                }
            }
            window.invalidateShadow();
            patched += 1;
            if debug {
                eprintln!(
                    "material: patched window opaque={} effects={}",
                    window.isOpaque(),
                    content_view
                        .subviews()
                        .iter()
                        .filter(|view| view.downcast_ref::<NSVisualEffectView>().is_some())
                        .count()
                );
            }
        } else if let Some(effect) = ours {
            effect.removeFromSuperview();
            window.setOpaque(true);
            window.setBackgroundColor(None);
            window.invalidateShadow();
            patched += 1;
            if debug {
                eprintln!(
                    "material: patched window opaque={} effects={}",
                    window.isOpaque(),
                    content_view
                        .subviews()
                        .iter()
                        .filter(|view| view.downcast_ref::<NSVisualEffectView>().is_some())
                        .count()
                );
            }
        }
    }
    if debug {
        eprintln!(
            "material: appkit backdrop enabled={enabled} windows={} patched={patched}",
            app.windows().count()
        );
    }
}

fn material_enabled(mode: Option<WindowMode>, reduce_transparency: bool, requested: bool) -> bool {
    requested
        && !reduce_transparency
        && matches!(mode, Some(WindowMode::Normal | WindowMode::Maximized))
}

fn attributes(enabled: bool) -> WindowAttributes {
    // Incremental attributes leave titlebar, traffic lights and geometry alone.
    let mut attributes = WindowAttributes::default();
    attributes.transparent = Some(enabled);
    attributes.backdrop = Some(if enabled {
        Backdrop::Window
    } else {
        Backdrop::None
    });
    attributes
}

fn install(
    reduce_transparency: ReadSignal<bool>,
    preferences: Memo<MaterialPreferences>,
) -> Memo<bool> {
    let native_window = window::current_window();
    let observed_window = native_window.clone();
    let enabled = computed(move || {
        material_enabled(
            observed_window.state().map(|state| state.mode),
            reduce_transparency.get(),
            preferences.get().enabled,
        )
    });
    // NSH owns installing/removing the autoresizing native effect view and
    // clearing/restoring the window and host backgrounds on both macOS hosts.
    let reporting_window = native_window.clone();
    effect(move || {
        let active = enabled.get();
        native_window.set(attributes(active));
        #[cfg(target_os = "macos")]
        if material_debug() {
            let mode = reporting_window.state().map(|state| state.mode);
            eprintln!(
                "material: active={active} mode={mode:?} reduce={} requested={}",
                reduce_transparency.get(),
                preferences.get().enabled
            );
        }
        // Effects run on the UI thread, which is AppKit's main thread. Inert
        // under the GPUI host, whose windows are not NSH's declared class.
        #[cfg(target_os = "macos")]
        install_appkit_backdrop(active);
    });
    enabled
}

/// One process-wide desired state: views re-render and mount more than once.
#[cfg(target_os = "macos")]
static APPKIT_BACKDROP_DESIRED: AtomicBool = AtomicBool::new(false);
/// AppKit work is main-thread only; effects and timers run on the engine thread.
/// `run_on_main_thread` schedules the closure at this turn's commit and keeps
/// running even if its future is dropped, so no reactive owner can cancel it.
#[cfg(target_os = "macos")]
fn install_appkit_backdrop(enabled: bool) {
    APPKIT_BACKDROP_DESIRED.store(enabled, Ordering::Release);
    drop(run_on_main_thread(|| {
        sync_appkit_backdrop(APPKIT_BACKDROP_DESIRED.load(Ordering::Acquire));
    }));
}

fn surface(enabled: Memo<bool>, preferences: Memo<MaterialPreferences>) -> View {
    view().absolute().inset(px(0.0)).bg(move || {
        if enabled.get() {
            style::tint(
                ColorRole::Shell,
                tokens::shell_tint(preferences.get().intensity),
            )
        } else {
            style::color(ColorRole::Shell)
        }
    })
}

fn workspace_opacity(
    enabled: Memo<bool>,
    preferences: Memo<MaterialPreferences>,
    dark: Memo<bool>,
) -> Memo<f32> {
    computed(move || {
        if enabled.get() {
            tokens::workspace_tint(preferences.get().intensity, dark.get())
        } else {
            1.0
        }
    })
}

/// Install one window backdrop and share its effective mode with the reading plane.
pub(crate) fn mount(preferences: Memo<MaterialPreferences>, dark: Memo<bool>) -> (View, Memo<f32>) {
    // Fail closed until AppKit has supplied its accessibility setting. NSH's
    // environment exposes Reduce Motion, but not Reduce Transparency yet.
    let reduce_transparency = signal(true);
    spawn(async move {
        loop {
            let reduce = run_on_main_thread(|| {
                use nsh_platform_macos::{objc2::MainThreadMarker, objc2_app_kit::NSWorkspace};
                if MainThreadMarker::new().is_none() {
                    return true;
                }
                NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceTransparency()
            })
            .await
            .unwrap_or(true);
            if reduce_transparency.get() != reduce {
                reduce_transparency.set(reduce);
            }
            // Owner-scoped polling covers both AppKit and the opt-in GPUI host;
            // only a bool crosses threads, and disposal cancels the task/timer.
            timer(Duration::from_millis(500)).await;
        }
    });
    let enabled = install(reduce_transparency.read_only(), preferences);
    (
        surface(enabled, preferences),
        workspace_opacity(enabled, preferences, dark),
    )
}

#[cfg(test)]
mod tests;
