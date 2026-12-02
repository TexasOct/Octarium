//! Size bounds shared by window projections and their resize controls.

/// A host-owned size preference. Controls compute proposals in the host's units
/// and leave persistence and layout projection to the host.
pub trait Resizable {
    fn limits(&self) -> ResizeLimits;
    fn apply(&self, size: f32);
}

/// Adapt an existing host callback without moving its state into the control.
pub fn resize_target(limits: ResizeLimits, apply: impl Fn(f32)) -> impl Resizable {
    struct Target<F> {
        limits: ResizeLimits,
        apply: F,
    }
    impl<F: Fn(f32)> Resizable for Target<F> {
        fn limits(&self) -> ResizeLimits {
            self.limits
        }
        fn apply(&self, size: f32) {
            (self.apply)(size);
        }
    }
    Target { limits, apply }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ResizeLimits {
    min: f32,
    max: f32,
}

impl ResizeLimits {
    pub const fn new(min: f32, max: f32) -> Self {
        assert!(min.is_finite() && max.is_finite() && min <= max);
        Self { min, max }
    }

    pub const fn min(self) -> f32 {
        self.min
    }
    pub const fn max(self) -> f32 {
        self.max
    }

    pub fn clamp(self, size: f32) -> f32 {
        size.clamp(self.min, self.max)
    }
}
