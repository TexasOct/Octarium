use std::sync::Arc;

use gpui_kit::{DevicePixels, SvgSize, TestAppContext, size};

use super::{FileIconImages, FileTreeIcon as Glyph, IconAssets, core::CoreIcon};

/// The theme is generated, untracked artwork. Tests that assert upstream
/// associations only run on a machine that generated it; the tracked core
/// fallback and the layout/interaction tests always run.
fn theme_installed() -> bool {
    if IconAssets::global().is_available() {
        return true;
    }
    eprintln!("skipping Atom theme assertions: run scripts/import-atom-material-icons.py");
    false
}

#[test]
fn theme_artwork_is_discovered_from_untracked_resources() {
    if !theme_installed() {
        return;
    }
    let assets = IconAssets::global();
    assert!(assets.asset_root().join("index.json").is_file());
    assert!(assets.asset_root().join("files").is_dir());
    assert!(assets.read_asset("files/file").is_some());
}

#[test]
fn upstream_associations_distinguish_languages_tools_and_compound_extensions() {
    if !theme_installed() {
        return;
    }
    for (name, expected) in [
        ("README.md", "files/readme"),
        ("AGENTS.md", "files/markdown"),
        ("Cargo.toml", "files/cargo"),
        ("Cargo.lock", "files/cargo"),
        ("package.json", "files/npm"),
        ("pnpm-lock.yaml", "files/pnpm"),
        ("main.RS", "files/rust"),
        ("component.ts", "files/typeScript"),
        ("component.tsx", "files/jsx"),
        ("types.d.ts", "files/dts"),
        ("app.js", "files/nodejs"),
        ("biome.jsonc", "files/biome"),
        ("无扩展名", "files/file"),
    ] {
        assert_eq!(Glyph::file(name).key, expected, "{name}");
    }
    for (name, expected) in [
        (".git", "git"),
        (".github", "github"),
        ("node_modules", "node"),
        ("src", "src"),
        ("docs", "docs"),
        ("tests", "tests"),
    ] {
        assert_eq!(
            Glyph::folder(name, false).key,
            format!("folders/{expected}")
        );
        assert_eq!(
            Glyph::folder(name, true).key,
            format!("foldersOpen/{expected}")
        );
    }
    // Unknown folders keep the upstream default pair.
    assert_eq!(Glyph::folder("no-such-folder", false).key, "folders/folder");
    assert_eq!(
        Glyph::folder("no-such-folder", true).key,
        "foldersOpen/folder"
    );
}

#[test]
fn every_index_reference_resolves_to_installed_artwork() {
    if !theme_installed() {
        return;
    }
    let assets = IconAssets::global();
    for (name, key) in assets.index_snapshot().unwrap().file_names.iter() {
        assert!(assets.read_asset(key).is_some(), "{name} -> {key}");
    }
    for (extension, key) in assets.index_snapshot().unwrap().extensions.iter() {
        assert!(assets.read_asset(key).is_some(), "{extension} -> {key}");
    }
    for (name, (closed, open)) in assets.index_snapshot().unwrap().folders.iter() {
        assert!(assets.read_asset(closed).is_some(), "{name} closed");
        assert!(assets.read_asset(open).is_some(), "{name} open");
    }
    for (key, dark) in assets.index_snapshot().unwrap().dark.iter() {
        assert!(assets.read_asset(dark).is_some(), "{key} -> {dark}");
    }
}

#[test]
fn missing_theme_falls_back_to_core_artwork_and_rejects_unsafe_keys() {
    let directory = tempfile::tempdir().unwrap();
    let assets = IconAssets::load(directory.path());
    assert!(!assets.is_available());
    assert!(assets.read_asset("files/rust").is_none());
    for unsafe_key in ["../escape", "/absolute", "files/../../escape", "a\\b", ""] {
        assert!(assets.read_asset(unsafe_key).is_none(), "{unsafe_key}");
    }
    // The fallback artwork is embedded, so a missing theme still renders.
    assert!(!CoreIcon::File.bytes().is_empty());
}

#[gpui_kit::test]
fn core_artwork_renders_without_theme(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let renderer = cx.svg_renderer();
        for core in CoreIcon::ALL {
            let parsed = renderer
                .parse_svg(core.bytes())
                .unwrap_or_else(|error| panic!("{}: {error}", core.id()));
            let image = renderer
                .render_parsed(
                    &parsed,
                    SvgSize::Size(size(DevicePixels(32), DevicePixels(32))),
                )
                .unwrap_or_else(|error| panic!("{}: {error}", core.id()));
            assert_eq!(image.size(0).width, DevicePixels(32));
            let pixels = image.as_bytes(0).expect("core raster");
            assert!(
                pixels.as_chunks::<4>().0.iter().any(|pixel| pixel[3] > 0),
                "blank icon: {}",
                core.id()
            );
        }
    });
}

#[gpui_kit::test]
fn theme_artwork_keeps_its_own_colors(cx: &mut TestAppContext) {
    if !theme_installed() {
        return;
    }
    let bytes = IconAssets::global().read_asset("files/rust").unwrap();
    cx.update(|cx| {
        let parsed = cx.svg_renderer().parse_svg(&bytes).unwrap();
        let image = cx.svg_renderer().render_parsed(&parsed, 1.).unwrap();
        assert!(
            image
                .as_bytes(0)
                .unwrap()
                .as_chunks::<4>()
                .0
                .iter()
                .any(|p| p[3] > 0 && (p[0] != p[1] || p[1] != p[2])),
            "Atom artwork must not become a monochrome alpha mask"
        );
    });
}

#[gpui_kit::test]
fn raster_cache_reuses_images_keeps_sizes_separate_and_stays_bounded(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let mut cache = FileIconImages::default();
        let core = CoreIcon::File;
        let small = cache.raster(core.id(), core.bytes(), 16, cx).unwrap();
        assert!(
            Arc::ptr_eq(&small, &cache.hit(core.id(), 16).unwrap()),
            "a cache hit must not rasterize again"
        );
        // Tree rows and dock tabs use different glyph sizes; each keeps its own
        // raster instead of evicting the other on every frame.
        let tab_size = cache.raster(core.id(), core.bytes(), 40, cx).unwrap();
        assert!(!Arc::ptr_eq(&small, &tab_size));
        assert_eq!(tab_size.size(0).width, DevicePixels(40));
        assert!(Arc::ptr_eq(&small, &cache.hit(core.id(), 16).unwrap()));
        assert_eq!(cache.entries.len(), 2);
        for core in CoreIcon::ALL {
            cache.raster(core.id(), core.bytes(), 24, cx).unwrap();
        }
        assert_eq!(cache.entries.len(), 2 + CoreIcon::ALL.len());
        assert!(cache.entries.len() <= FileIconImages::CAPACITY);
    });
}
