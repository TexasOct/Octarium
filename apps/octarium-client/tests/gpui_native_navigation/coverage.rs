//! Uses the same plain NSView attachment class GPUI Fast allocates. Never opens
//! or activates a window, and never injects events into the user's application.
use nsh_platform_macos::{
    objc2::{MainThreadMarker, MainThreadOnly, msg_send, rc::Retained, runtime::AnyObject},
    objc2_app_kit::NSView,
    objc2_foundation::{NSPoint, NSRect, NSSize},
};

use super::native_coverage::Coverage;

fn contains(r: [f32; 4], p: [f32; 2]) -> bool {
    p[0] >= r[0] && p[1] >= r[1] && p[0] < r[0] + r[2] && p[1] < r[1] + r[3]
}

pub fn run() {
    let mtm = MainThreadMarker::new().unwrap();
    let frame = NSRect::new(NSPoint::new(0., 0.), NSSize::new(400., 240.));
    let root = NSView::initWithFrame(NSView::alloc(mtm), frame);
    let underlay = NSView::initWithFrame(NSView::alloc(mtm), frame);
    let attachment = NSView::initWithFrame(NSView::alloc(mtm), frame);
    let input = NSView::initWithFrame(NSView::alloc(mtm), frame);
    root.addSubview(&underlay);
    root.addSubview(&attachment);
    attachment.addSubview(&input);
    attachment.setWantsLayer(true);
    let coverage = Coverage::new(attachment.clone());
    coverage.update([400., 240.], &[[10., 20., 100., 80.]], &[], false);
    let layer: Retained<AnyObject> = unsafe { msg_send![&*attachment, layer] };
    let mask: Retained<AnyObject> = unsafe { msg_send![&*layer, mask] };
    let tiles: Retained<AnyObject> = unsafe { msg_send![&*mask, sublayers] };
    let count: usize = unsafe { msg_send![&*tiles, count] };
    assert_eq!(
        count, 4,
        "paint mask subtracts the same popup rectangle as hit testing"
    );
    let rects = coverage.input_rects();
    assert!(!rects.iter().any(|r| contains(*r, [30., 40.])));
    assert!(rects.iter().any(|r| contains(*r, [200., 100.])));
    // Coverage uses top-left logical coordinates; the plain NSView is unflipped.
    let covered = NSPoint::new(30., 240. - 40.);
    let hit = root.hitTest(covered).unwrap();
    assert_eq!(
        Retained::as_ptr(&hit),
        Retained::as_ptr(&underlay),
        "covered native parent must fall through to the NSH/GPUI scene"
    );
    let hit = root.hitTest(NSPoint::new(200., 100.)).unwrap();
    assert_eq!(
        Retained::as_ptr(&hit),
        Retained::as_ptr(&input),
        "uncovered terminal/editor stays interactive"
    );
    assert!(
        !attachment.isHidden(),
        "a small popup cannot hide the whole terminal"
    );
    coverage.update([400., 240.], &[], &[], false);
    let mask: Option<Retained<AnyObject>> = unsafe { msg_send![&*layer, mask] };
    assert!(mask.is_none(), "closing a popup removes its paint mask");
    let hit = root.hitTest(covered).unwrap();
    assert_eq!(
        Retained::as_ptr(&hit),
        Retained::as_ptr(&input),
        "closing a popup restores the same native view"
    );
    coverage.update([400., 240.], &[], &[[20., 20., 200., 120., 12.]], false);
    let mask: Retained<AnyObject> = unsafe { msg_send![&*layer, mask] };
    let clip: Retained<AnyObject> = unsafe { msg_send![&*mask, mask] };
    let tiles: Retained<AnyObject> = unsafe { msg_send![&*clip, sublayers] };
    let tile: Retained<AnyObject> = unsafe { msg_send![&*tiles, objectAtIndex: 0usize] };
    let radius: f64 = unsafe { msg_send![&*tile, cornerRadius] };
    assert_eq!(radius, 12., "paint mask retains rounded ancestor clipping");
    let rects = coverage.input_rects();
    assert!(!rects.iter().any(|r| contains(*r, [20., 20.])));
    assert!(rects.iter().any(|r| contains(*r, [60., 60.])));
    for r in rects {
        assert!(r[0] >= 20. && r[1] >= 20. && r[0] + r[2] <= 220. && r[1] + r[3] <= 140.);
    }
    let outside = root.hitTest(NSPoint::new(250., 100.)).unwrap();
    assert_eq!(
        Retained::as_ptr(&outside),
        Retained::as_ptr(&underlay),
        "ancestor clip cannot leave a native input blocker outside its viewport"
    );
    let corner = root.hitTest(NSPoint::new(20., 240. - 20.)).unwrap();
    assert_eq!(
        Retained::as_ptr(&corner),
        Retained::as_ptr(&underlay),
        "rounded clip and hit shape must agree"
    );
    let inside = root.hitTest(NSPoint::new(60., 240. - 60.)).unwrap();
    assert_eq!(Retained::as_ptr(&inside), Retained::as_ptr(&input));
    coverage.update([400., 240.], &[], &[], true);
    let mask: Option<Retained<AnyObject>> = unsafe { msg_send![&*layer, mask] };
    assert!(
        mask.is_none(),
        "a modal blocks input without erasing terminal paint"
    );
    assert!(coverage.input_rects().is_empty());
    let hit = root.hitTest(covered).unwrap();
    assert_eq!(
        Retained::as_ptr(&hit),
        Retained::as_ptr(&underlay),
        "full modal blocks native input"
    );
    coverage.update([400., 240.], &[], &[], false);
    attachment.setFrameOrigin(NSPoint::new(50., 30.));
    coverage.update([400., 240.], &[[10., 20., 100., 80.]], &[], false);
    let hit = root.hitTest(NSPoint::new(80., 30. + 240. - 40.)).unwrap();
    assert_eq!(
        Retained::as_ptr(&hit),
        Retained::as_ptr(&underlay),
        "parent-space hit point must be converted to the attachment"
    );
    // GPUI's composition input tree uses the *submitted* bounds, independently
    // of AppKit hitTest:. Empty submitted bounds must not collapse the visual
    // native slot, or retaining the terminal would just trade clicks for blanks.
    coverage.set_visual_size([400., 240.]);
    attachment.setFrame(NSRect::new(NSPoint::new(50., 270.), NSSize::new(0., 0.)));
    assert_eq!(
        attachment.frame().size,
        NSSize::new(400., 240.),
        "empty GPUI input bounds must retain the full native visual frame"
    );
    assert_eq!(
        attachment.frame().origin,
        NSPoint::new(50., 30.),
        "the zero-sized top-left anchor must expand toward the slot bottom"
    );
    let hit = root.hitTest(NSPoint::new(250., 130.)).unwrap();
    assert_eq!(
        Retained::as_ptr(&hit),
        Retained::as_ptr(&input),
        "uncovered native input still uses the original responder/capture path"
    );
    let hit = root.hitTest(NSPoint::new(80., 230.)).unwrap();
    assert_eq!(
        Retained::as_ptr(&hit),
        Retained::as_ptr(&underlay),
        "popup clicks must reach GPUI with empty composition input bounds"
    );
    coverage.set_visual_size([320., 180.]);
    assert_eq!(
        attachment.frame(),
        NSRect::new(NSPoint::new(50., 90.), NSSize::new(320., 180.)),
        "size-only changes must update the visual frame even when GPUI deduplicates its zero anchor"
    );
    attachment.setFrame(NSRect::new(NSPoint::new(50., 270.), NSSize::new(0., 0.)));
    assert_eq!(
        attachment.frame(),
        NSRect::new(NSPoint::new(50., 90.), NSSize::new(320., 180.)),
        "later GPUI composition synchronization must preserve the resized visual frame"
    );
    println!("coverage: empty GPUI input bounds retain native visuals and regional AppKit routing");
}
