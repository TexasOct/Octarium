//! Atom Material Icons resolved at runtime from a local, untracked directory.
//!
//! `scripts/import-atom-material-icons.py` writes `index.json` and the per-type
//! SVG artwork into a generated `theme/` directory that git ignores, so nothing
//! here is compiled into the binary and a regenerated theme needs no rebuild.
//! Only the small `core/` fallback set is embedded; see
//! `resources/atom-material-icons/README.md`.

mod core;
#[cfg(test)]
mod tests;

use core::CoreIcon;
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, OnceLock},
};

use gpui_kit::{
    App, DevicePixels, RenderImage, SvgSize, Window, component::ActiveTheme as _, size,
};
use serde::Deserialize;

const INDEX_FILE: &str = "index.json";
const SCHEMA: u32 = 1;
const THEME_DIR: &str = "theme";
/// Points directly at a generated theme directory, bypassing discovery.
const ASSET_DIR_ENV: &str = "OCTARIUM_ATOM_ICON_DIR";
/// Shared with the UI metadata store so per-user assets live together.
const DATA_DIR_ENV: &str = "OCTARIUM_UI_DATA_DIR";

#[derive(Deserialize)]
struct RawIndex {
    schema: u32,
    #[serde(default)]
    dark: BTreeMap<String, String>,
    #[serde(default)]
    file_names: BTreeMap<String, String>,
    #[serde(default)]
    extensions: BTreeMap<String, String>,
    #[serde(default)]
    folders: BTreeMap<String, (String, String)>,
}

/// The generated icon theme, discovered once per process.
pub(super) struct IconAssets {
    root: PathBuf,
    index: Option<RawIndex>,
}

impl IconAssets {
    fn global() -> &'static Self {
        static ASSETS: OnceLock<IconAssets> = OnceLock::new();
        ASSETS.get_or_init(Self::discover)
    }

    fn discover() -> Self {
        let candidates = asset_candidates();
        let found = candidates
            .iter()
            .find(|root| root.join(INDEX_FILE).is_file())
            .cloned();
        let assets = match &found {
            Some(root) => Self::load(root.clone()),
            // Keep the primary location so diagnostics can report what is missing.
            None => Self {
                root: candidates.into_iter().next().unwrap_or_default(),
                index: None,
            },
        };
        // The theme is generated and untracked, so a fresh checkout intentionally
        // starts on the core fallback set. Say so once instead of silently using
        // generic icons.
        if !assets.is_available() {
            eprintln!(
                "Files icons: Atom Material theme not installed at {}; using core fallback. Run scripts/import-atom-material-icons.py",
                assets.root.display()
            );
        }
        assets
    }

    fn load(root: impl Into<PathBuf>) -> Self {
        let root = root.into();
        let index = std::fs::read(root.join(INDEX_FILE))
            .ok()
            .and_then(|bytes| serde_json::from_slice::<RawIndex>(&bytes).ok())
            .filter(|index| index.schema == SCHEMA);
        Self { root, index }
    }

    fn is_available(&self) -> bool {
        self.index.is_some()
    }

    /// Test-only inspection of the generated association index.
    #[cfg_attr(not(test), expect(dead_code))]
    fn asset_root(&self) -> &Path {
        &self.root
    }

    /// Test-only inspection of the generated association index.
    #[cfg_attr(not(test), expect(dead_code))]
    fn index_snapshot(&self) -> Option<&RawIndex> {
        self.index.as_ref()
    }

    fn file_icon(&self, name: &str) -> Option<&str> {
        self.index
            .as_ref()?
            .file_names
            .get(name)
            .map(String::as_str)
    }

    fn extension_icon(&self, extension: &str) -> Option<&str> {
        self.index
            .as_ref()?
            .extensions
            .get(extension)
            .map(String::as_str)
    }

    fn folder_icons(&self, name: &str) -> Option<(&str, &str)> {
        let (closed, open) = self.index.as_ref()?.folders.get(name)?;
        Some((closed.as_str(), open.as_str()))
    }

    fn dark_icon(&self, key: &str) -> Option<&str> {
        self.index.as_ref()?.dark.get(key).map(String::as_str)
    }

    /// Read one SVG only on a cache miss. A missing or unsafe path resolves to
    /// the embedded core artwork instead of leaving the row without an icon.
    fn read_asset(&self, key: &str) -> Option<Vec<u8>> {
        if !is_safe_key(key) {
            return None;
        }
        std::fs::read(self.root.join(format!("{key}.svg"))).ok()
    }
}

/// Asset keys are generated from upstream names; reject anything that could
/// escape the theme directory before touching the filesystem.
fn is_safe_key(key: &str) -> bool {
    !key.is_empty()
        && !key.starts_with('/')
        && !key.contains('\\')
        && !key.contains("..")
        && key
            .split('/')
            .all(|segment| !segment.is_empty() && segment != ".")
}

fn asset_candidates() -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    if let Some(root) = std::env::var_os(ASSET_DIR_ENV) {
        candidates.push(PathBuf::from(root));
    }
    candidates.push(data_dir().join(THEME_DIR));
    candidates.push(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("resources/atom-material-icons")
            .join(THEME_DIR),
    );
    candidates
}

fn data_dir() -> PathBuf {
    if let Some(path) = std::env::var_os(DATA_DIR_ENV) {
        return PathBuf::from(path).join("atom-material-icons");
    }
    if cfg!(target_os = "windows") {
        return std::env::var_os("LOCALAPPDATA")
            .or_else(|| std::env::var_os("APPDATA"))
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."))
            .join("octarium-ui/atom-material-icons");
    }
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    if cfg!(target_os = "macos") {
        home.join("Library/Application Support/octarium-ui/atom-material-icons")
    } else {
        std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".local/share"))
            .join("octarium-ui/atom-material-icons")
    }
}

/// A resolved icon: the theme key to look up plus the core artwork to use when
/// that key is not installed on this machine.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(super) struct FileTreeIcon {
    key: &'static str,
    fallback: CoreIcon,
}

impl FileTreeIcon {
    const DEFAULT_FILE: &'static str = "files/file";
    const DEFAULT_FOLDER: &'static str = "folders/folder";
    const DEFAULT_FOLDER_OPEN: &'static str = "foldersOpen/folder";

    pub(super) const LINK: Self = Self::fixed("files/link", CoreIcon::Link);
    pub(super) const WARNING: Self = Self::fixed("ui/warning", CoreIcon::Warning);
    pub(super) const ERROR: Self = Self::fixed("ui/error", CoreIcon::Error);
    pub(super) const LOADING: Self = Self::fixed("ui/loading", CoreIcon::Loading);

    const fn fixed(key: &'static str, fallback: CoreIcon) -> Self {
        Self { key, fallback }
    }

    pub(super) fn folder(name: &str, expanded: bool) -> Self {
        let assets = IconAssets::global();
        let (closed, open) = assets
            .folder_icons(&name.to_ascii_lowercase())
            .unwrap_or((Self::DEFAULT_FOLDER, Self::DEFAULT_FOLDER_OPEN));
        if expanded {
            Self::fixed(open, CoreIcon::FolderOpen)
        } else {
            Self::fixed(closed, CoreIcon::Folder)
        }
    }

    /// Exact names win over compound extensions, then the longest suffix wins.
    /// Classification is presentation only: it never changes file capabilities.
    pub(super) fn file(name: &str) -> Self {
        let assets = IconAssets::global();
        let name = name.to_ascii_lowercase();
        let key = assets
            .file_icon(&name)
            .or_else(|| {
                name.match_indices('.')
                    .find_map(|(ix, _)| assets.extension_icon(&name[ix + 1..]))
            })
            .unwrap_or(Self::DEFAULT_FILE);
        Self::fixed(key, CoreIcon::File)
    }

    fn core(self) -> CoreIcon {
        self.fallback
    }

    /// Dark-background artwork exists for many upstream icons; it is a separate
    /// file rather than a theme tint, so the original colors stay intact.
    fn resolve(self, assets: &IconAssets, dark: bool) -> (&str, CoreIcon) {
        let dark_key = if dark {
            assets.dark_icon(self.key)
        } else {
            None
        };
        (dark_key.unwrap_or(self.key), self.core())
    }
}

/// Process-wide raster cache shared by tree rows and dock tab titles. Icons are
/// immutable artwork, so one entry per key and display density is enough.
fn shared() -> &'static Mutex<FileIconImages> {
    static IMAGES: OnceLock<Mutex<FileIconImages>> = OnceLock::new();
    IMAGES.get_or_init(|| Mutex::new(FileIconImages::default()))
}

/// Resolved artwork for one icon at a logical size, reused across the tree and
/// the dock. Returns `None` when the SVG cannot be rendered.
pub(super) fn image(
    icon: FileTreeIcon,
    logical_size: gpui_kit::Pixels,
    window: &Window,
    cx: &App,
) -> Option<Arc<RenderImage>> {
    let mut images = shared()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    images.image(icon, cx.theme().is_dark(), logical_size, window, cx)
}

/// Shared raster cache. One entry per artwork and rasterised size, so tree rows
/// (a fixed interface icon) and dock tabs (a rem-based glyph) can use different
/// sizes under the same zoom without evicting each other every frame. Browsing
/// arbitrary filenames or changing zoom cannot grow it without bound.
#[derive(Default)]
pub(super) struct FileIconImages {
    entries: BTreeMap<(&'static str, i32), CachedIcon>,
    clock: u64,
}

struct CachedIcon {
    image: Arc<RenderImage>,
    last_use: u64,
}

impl FileIconImages {
    const CAPACITY: usize = 256;

    pub(super) fn image(
        &mut self,
        icon: FileTreeIcon,
        dark: bool,
        logical_size: gpui_kit::Pixels,
        window: &Window,
        cx: &App,
    ) -> Option<Arc<RenderImage>> {
        let assets = IconAssets::global();
        // Raster dimensions are a physical boundary, not product layout.
        let device_size = (f32::from(logical_size) * window.scale_factor())
            .ceil()
            .max(1.) as i32;
        let (key, fallback) = icon.resolve(assets, dark);
        // A cache hit must not touch the filesystem: this runs for every visible
        // row and every dock tab on every frame.
        if let Some(image) = self.hit(key, device_size) {
            return Some(image);
        }
        match assets.read_asset(key) {
            Some(bytes) => self.raster(key, &bytes, device_size, cx),
            None => self.raster(fallback.id(), fallback.bytes(), device_size, cx),
        }
    }

    fn hit(&mut self, key: &'static str, device_size: i32) -> Option<Arc<RenderImage>> {
        self.clock = self.clock.wrapping_add(1);
        let cached = self.entries.get_mut(&(key, device_size))?;
        cached.last_use = self.clock;
        Some(cached.image.clone())
    }

    fn raster(
        &mut self,
        key: &'static str,
        data: &[u8],
        device_size: i32,
        cx: &App,
    ) -> Option<Arc<RenderImage>> {
        self.clock = self.clock.wrapping_add(1);
        let dimensions = SvgSize::Size(size(DevicePixels(device_size), DevicePixels(device_size)));
        let parsed = cx.svg_renderer().parse_svg(data).ok()?;
        let image = cx.svg_renderer().render_parsed(&parsed, dimensions).ok()?;
        if self.entries.len() >= Self::CAPACITY {
            let oldest = self
                .entries
                .iter()
                .min_by_key(|(_, cached)| cached.last_use)
                .map(|(key, _)| *key);
            if let Some(oldest) = oldest {
                self.entries.remove(&oldest);
            }
        }
        self.entries.insert(
            (key, device_size),
            CachedIcon {
                image: image.clone(),
                last_use: self.clock,
            },
        );
        Some(image)
    }
}
