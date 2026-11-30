//! The Octarium client on iOS: nsh's release runner around the app's Rust root.
//!
//! The mobile client is client-only. It attaches to a daemon someone else runs
//! and never starts, supervises or stops one: `octarium-daemon-manager` is not
//! in this graph at all (`apps/octarium-client/src/management.rs` keeps the
//! attach-only value types), and the runner links no JS runtime.
//!
//! `packaging/ios_sim_package.py` builds this binary for
//! `aarch64-apple-ios-sim` and assembles it into `Octarium.app`.

/// Runs the app until it quits.
#[cfg(target_os = "ios")]
fn main() {
    nsh_platform_ios::set_ui_sets(vec![
        nsh_base::registry(),
        octarium_client::__nsh_native_module(),
    ]);
    nsh_platform_ios::set_components(octarium_client::__nsh_native_components_ios);
    nsh_ios_app::run_rust(app_root());
}

/// The app's root (`nsh.json` `"root"` `App`), with its id and metadata.
#[cfg(target_os = "ios")]
fn app_root() -> nsh_platform_ios::Root {
    nsh_core::element::Root::of::<octarium_client::App>()
        .app_id("com.octarium.client")
        .app_info_json(concat!(
            "{\"id\":\"com.octarium.client\",\"name\":\"Octarium\",\"version\":\"",
            env!("CARGO_PKG_VERSION"),
            "\",\"build\":null,\"development\":false}"
        ))
}

/// iOS is the only target this runner builds for.
#[cfg(not(target_os = "ios"))]
fn main() {
    eprintln!(
        "nsh-app-octarium-client-rust-ios is the Octarium client's iOS executable; \
         build it for an iOS target (see packaging/ios_sim_package.py)"
    );
    std::process::exit(1);
}
