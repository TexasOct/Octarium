//! Retained client policy and GPUI integration against an owned real daemon.
//! Physical filesystem/watch/PTY execution never runs in the client process.
#[path = "support/binaries.rs"]
mod binaries;
#[path = "support/process.rs"]
mod support;

#[path = "client_ui/capture.rs"]
mod capture;
#[path = "client_ui/client_events.rs"]
mod client_events;
#[path = "client_ui/file_images.rs"]
mod file_images;
#[path = "client_ui/file_tree_watch.rs"]
mod file_tree_watch;
#[path = "client_ui/files.rs"]
mod files;
#[path = "client_ui/files_surface.rs"]
mod files_surface;
#[path = "client_ui/fixture.rs"]
mod fixture;
#[path = "client_ui/writers.rs"]
mod writers;
