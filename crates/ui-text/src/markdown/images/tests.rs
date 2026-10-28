use std::sync::{Arc, Mutex};

use gpui_kit::{Context, Render, TestAppContext, test::TestWindowExt as _};

use super::*;

struct Host {
    width: f32,
    source: SharedString,
    host: FileOpenHost,
}
impl Render for Host {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div().id("viewport").test_support().w(px(self.width)).child(
            super::super::render_shared_with_file_host(
                "image-document",
                self.source.clone(),
                &theme::MaterialTokens::current(cx),
                "Menlo".into(),
                Some(self.host.clone()),
            ),
        )
    }
}
#[gpui_kit::test]
fn markdown_image_fits_column_and_opens_original_file(cx: &mut TestAppContext) {
    crate::init_themed_app(cx);
    let calls = Arc::new(Mutex::new(Vec::new()));
    let opened = calls.clone();
    let bytes: Arc<[u8]> = crate::image::tests::png(1200, 600).into();
    let tall: Arc<[u8]> = crate::image::tests::png(200, 4000).into();
    let reads = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let read_count = reads.clone();
    let output = std::rc::Rc::new(std::cell::RefCell::new(None));
    let out = output.clone();
    let (_, cx) = cx.add_window_view(|window, cx| {
        let host = cx.new(|_| Host {
            width: 300.,
            source: "before\n\n![screenshot](shot.png)\n\nafter".into(),
            host: FileOpenHost {
                label: "Open file".into(),
                anchor: None,
                open: Arc::new(move |target, _, _| {
                    opened.lock().unwrap().push(target.original.clone());
                    true
                }),
                images: Some(crate::image::ImageLoader::new(move |path| {
                    read_count.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    match path.to_str().unwrap() {
                        "shot.png" => Ok(bytes.clone()),
                        "tall.png" => Ok(tall.clone()),
                        _ => Err("Missing image".into()),
                    }
                })),
            },
        });
        out.replace(Some(host.clone()));
        gpui_kit::component::Root::new(host, window, cx)
    });
    let host = output.borrow().as_ref().unwrap().clone();
    cx.run_until_parked();
    let image_id = "markdown-image-8";
    cx.update(|window, cx| {
        window.render_frame(cx);
        let image = window.find(image_id);
        assert!(image.visible());
        assert!(image.bounds().size.width <= px(300.));
        assert!(image.bounds().size.height > px(100.));
        assert!(image.bounds().size.height <= px(155.));
        window.click(image_id, cx);
        window.dispatch_action(Box::new(gpui_kit::base::input::SelectAll), cx);
        window.dispatch_action(Box::new(gpui_kit::base::input::Copy), cx);
    });
    cx.run_until_parked();
    assert_eq!(
        cx.update(|_, cx| cx.read_from_clipboard().and_then(|item| item.text())),
        Some("before\n\n![screenshot](shot.png)\n\nafter".into())
    );
    assert_eq!(*calls.lock().unwrap(), vec!["shot.png"]);
    host.update(cx, |host, cx| {
        host.width = 180.;
        cx.notify();
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.find(image_id).bounds().size.width <= px(180.));
        assert!(window.find(image_id).bounds().size.height > px(50.));
    });
    assert_eq!(
        reads.load(std::sync::atomic::Ordering::Relaxed),
        1,
        "resize must reuse decoded pixels"
    );
    host.update(cx, |host, cx| {
        host.source = "![long screenshot][image]\n\n[image]: tall.png".into();
        cx.notify();
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        let image = window.find("markdown-image-0");
        assert!(image.bounds().size.height > px(0.));
        // The raster cap excludes the button's two physical border edges.
        assert!(image.bounds().size.height <= window.rem_size() * 32. + px(2.));
        assert!(image.bounds().size.width <= px(180.));
        window.click("markdown-image-0", cx);
        window.press("enter", cx);
        window.dispatch_action(Box::new(gpui_kit::base::input::SelectAll), cx);
        window.dispatch_action(Box::new(gpui_kit::base::input::Copy), cx);
    });
    cx.run_until_parked();
    assert_eq!(
        calls.lock().unwrap().as_slice(),
        ["shot.png", "tall.png", "tall.png"],
        "pointer and keyboard activate the same target"
    );
    assert_eq!(
        cx.update(|_, cx| cx.read_from_clipboard().and_then(|item| item.text())),
        Some("![long screenshot][image]\n\n[image]: tall.png".into())
    );
    host.update(cx, |host, cx| {
        host.source = "![broken](missing.png)".into();
        cx.notify();
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(
            window.try_find("markdown-image-0").is_none(),
            "failed images retain literal source, not an empty button"
        );
    });
}
