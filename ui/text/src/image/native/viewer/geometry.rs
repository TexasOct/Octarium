//! Viewer-local geometry in logical points. No decoding or native-node ownership.
const INITIAL_VIEWPORT_FRACTION: f32 = 0.72;
const INITIAL_MAX_SIZE: (f32, f32) = (880.0, 640.0);

#[derive(Clone, Copy, Debug, PartialEq)]
enum Scale {
    Initial,
    Fit,
    Exact(f32),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Geometry {
    image: (f32, f32),
    viewport: (f32, f32),
    scale: Scale,
    pan: (f32, f32),
    has_initial: bool,
}

impl Default for Geometry {
    fn default() -> Self {
        Self {
            image: (1.0, 1.0),
            viewport: (0.0, 0.0),
            scale: Scale::Fit,
            pan: (0.0, 0.0),
            has_initial: false,
        }
    }
}

impl Geometry {
    #[cfg(test)]
    pub(super) fn image(&mut self, width: u32, height: u32) {
        self.image = (width.max(1) as f32, height.max(1) as f32);
        self.has_initial = false;
        self.fit();
    }

    pub(super) fn open(&mut self, width: u32, height: u32) {
        self.image = (width.max(1) as f32, height.max(1) as f32);
        self.has_initial = true;
        self.initial();
    }

    pub(super) fn resize(&mut self, width: f32, height: f32) {
        if width.is_finite() && height.is_finite() {
            self.viewport = (width.max(0.0), height.max(0.0));
            self.clamp_pan();
        }
    }

    fn fit_scale(self) -> f32 {
        if self.viewport.0 <= 0.0 || self.viewport.1 <= 0.0 {
            return 1.0;
        }
        (self.viewport.0 / self.image.0)
            .min(self.viewport.1 / self.image.1)
            .min(1.0)
    }

    fn initial_scale(self) -> f32 {
        if self.viewport.0 <= 0.0 || self.viewport.1 <= 0.0 {
            return 1.0;
        }
        let max_w = (self.viewport.0 * INITIAL_VIEWPORT_FRACTION).min(INITIAL_MAX_SIZE.0);
        let max_h = (self.viewport.1 * INITIAL_VIEWPORT_FRACTION).min(INITIAL_MAX_SIZE.1);
        (max_w / self.image.0).min(max_h / self.image.1).min(1.0)
    }

    pub(super) fn scale(self) -> f32 {
        match self.scale {
            Scale::Initial => self.initial_scale(),
            Scale::Fit => self.fit_scale(),
            Scale::Exact(scale) => scale,
        }
    }

    fn min_scale(self) -> f32 {
        // Even a very large portrait must remain reachable through Initial/Fit.
        if self.has_initial {
            self.initial_scale().min(self.fit_scale()).min(0.05)
        } else {
            self.fit_scale().min(0.05)
        }
    }

    pub(super) fn initial(&mut self) {
        self.scale = Scale::Initial;
        self.pan = (0.0, 0.0);
    }

    #[cfg(test)]
    pub(super) fn fit(&mut self) {
        self.scale = Scale::Fit;
        self.pan = (0.0, 0.0);
    }

    #[cfg(test)]
    pub(super) fn is_fit(self) -> bool {
        self.scale == Scale::Fit
    }

    pub(super) fn actual(&mut self) {
        self.scale = Scale::Exact(1.0);
        self.pan = (0.0, 0.0);
    }

    pub(super) fn can_zoom_in(self) -> bool {
        self.scale() < 8.0 - f32::EPSILON
    }

    pub(super) fn can_zoom_out(self) -> bool {
        self.scale() > self.min_scale() + f32::EPSILON
    }

    pub(super) fn center(self) -> (f32, f32) {
        (self.viewport.0 * 0.5, self.viewport.1 * 0.5)
    }

    pub(super) fn zoom(&mut self, factor: f32, anchor: (f32, f32)) {
        if !factor.is_finite() || factor <= 0.0 || !anchor.0.is_finite() || !anchor.1.is_finite() {
            return;
        }
        let old = self.scale();
        let new = (old * factor).clamp(self.min_scale(), 8.0);
        let center = self.center();
        self.pan = (
            anchor.0 - center.0 - (anchor.0 - center.0 - self.pan.0) * new / old,
            anchor.1 - center.1 - (anchor.1 - center.1 - self.pan.1) * new / old,
        );
        self.scale = Scale::Exact(new);
        self.clamp_pan();
    }

    pub(super) fn offset(self) -> (f32, f32) {
        self.pan
    }

    #[cfg(test)]
    pub(super) fn pan_to(&mut self, offset: (f32, f32)) {
        if offset.0.is_finite() && offset.1.is_finite() {
            self.pan = offset;
            self.clamp_pan();
        }
    }

    #[cfg(test)]
    pub(super) fn can_pan(self) -> bool {
        let size = self.size();
        size.0 > self.viewport.0 || size.1 > self.viewport.1
    }

    pub(super) fn can_drag(self) -> bool {
        self.viewport.0 > 0.0 && self.viewport.1 > 0.0
    }

    pub(super) fn drag_to(&mut self, offset: (f32, f32)) {
        if !offset.0.is_finite() || !offset.1.is_finite() {
            return;
        }
        if self.scale == Scale::Initial {
            self.scale = Scale::Exact(self.initial_scale());
        } else if self.scale == Scale::Fit {
            self.scale = Scale::Exact(self.fit_scale());
        }
        self.pan = offset;
        self.clamp_drag();
    }

    fn clamp_drag(&mut self) {
        let size = self.size();
        let x = ((size.0 - self.viewport.0).abs() * 0.5).max(0.0);
        let y = ((size.1 - self.viewport.1).abs() * 0.5).max(0.0);
        self.pan = (self.pan.0.clamp(-x, x), self.pan.1.clamp(-y, y));
    }

    fn clamp_pan(&mut self) {
        let size = self.size();
        let x = ((size.0 - self.viewport.0) * 0.5).max(0.0);
        let y = ((size.1 - self.viewport.1) * 0.5).max(0.0);
        self.pan = (self.pan.0.clamp(-x, x), self.pan.1.clamp(-y, y));
    }

    pub(super) fn size(self) -> (f32, f32) {
        (self.image.0 * self.scale(), self.image.1 * self.scale())
    }

    pub(super) fn origin(self) -> (f32, f32) {
        let size = self.size();
        (
            (self.viewport.0 - size.0) * 0.5 + self.pan.0,
            (self.viewport.1 - size.1) * 0.5 + self.pan.1,
        )
    }
}

#[cfg(test)]
mod tests;
