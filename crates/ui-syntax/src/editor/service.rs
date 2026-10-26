//! One resource I/O owner, automatic scans and explicit coalesced reload.
use std::{collections::VecDeque, path::PathBuf, time::Duration};

use gpui_kit::{Context, EventEmitter, Task, Window};

use crate::registry::{
    ResourceDiagnostic, ResourceKind, ResourceRegistry, ResourceStatus, import_file,
};

#[derive(Clone, Debug)]
pub struct ResourceChanged(pub ResourceStatus);

/// Retain once at app scope. Dropping the entity cancels its foreground tasks;
/// worker candidates own no UI entities and cannot publish to another owner.
pub struct SyntaxResources {
    registry: ResourceRegistry,
    directory: PathBuf,
    _scan_task: Task<()>,
    reload_task: Option<Task<()>>,
    pending_reload: bool,
    imports: VecDeque<PathBuf>,
    import_diagnostics: Vec<ResourceDiagnostic>,
}

impl EventEmitter<ResourceChanged> for SyntaxResources {}

impl SyntaxResources {
    /// Pass a registry built off-thread. Starts a bounded one-second scan.
    pub fn new(
        registry: ResourceRegistry,
        directory: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        crate::set_readonly_resources(registry.clone(), None, None, cx);
        let scan_task = cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                if this
                    .update_in(cx, |this, window, cx| this.scan(window, cx))
                    .is_err()
                {
                    break;
                }
            }
        });
        let mut this = Self {
            registry,
            directory,
            _scan_task: scan_task,
            reload_task: None,
            pending_reload: false,
            imports: VecDeque::new(),
            import_diagnostics: Vec::new(),
        };
        this.reload(window, cx);
        this
    }

    pub fn registry(&self) -> ResourceRegistry {
        self.registry.clone()
    }
    pub fn directory(&self) -> &std::path::Path {
        &self.directory
    }
    pub fn status(&self) -> ResourceStatus {
        let mut status = self.registry.status();
        status.diagnostics.extend(self.import_diagnostics.clone());
        status
    }
    pub fn loading(&self) -> bool {
        self.reload_task.is_some()
    }

    pub fn reload(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.reload_task.is_some() {
            self.pending_reload = true;
            return;
        }
        self.start(true, window, cx);
    }
    pub fn import(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        self.imports.push_back(path);
        self.reload(window, cx);
    }
    fn scan(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // A scan while work is running is coalesced into the next timer tick.
        if self.reload_task.is_none() {
            self.start(false, window, cx);
        }
    }
    fn start(&mut self, force: bool, window: &mut Window, cx: &mut Context<Self>) {
        let registry = self.registry.clone();
        let directory = self.directory.clone();
        let imports = std::mem::take(&mut self.imports);
        let had_imports = !imports.is_empty();
        let work = cx.background_executor().spawn(async move {
            let errors = imports
                .into_iter()
                .filter_map(|source| {
                    import_file(&source, &directory)
                        .err()
                        .map(|message| ResourceDiagnostic {
                            kind: ResourceKind::Directory,
                            path: Some(source),
                            message,
                        })
                })
                .collect::<Vec<_>>();
            let candidate = registry.prepare_reload(&directory, force || had_imports);
            (candidate, errors, had_imports)
        });
        self.reload_task = Some(cx.spawn_in(window, async move |this, cx| {
            let (candidate, errors, had_imports) = work.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.reload_task = None;
                let changed = this.registry.accept(candidate);
                if had_imports {
                    this.import_diagnostics = errors;
                }
                if changed || had_imports {
                    cx.emit(ResourceChanged(this.status()));
                    // Readonly Markdown leaves use this same accepted registry.
                    cx.refresh_windows();
                }
                cx.notify();
                if std::mem::take(&mut this.pending_reload) || !this.imports.is_empty() {
                    this.start(true, window, cx);
                }
            });
        }));
        cx.notify();
    }
}
