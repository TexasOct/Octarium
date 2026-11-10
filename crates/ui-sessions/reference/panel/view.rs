//! Frame composition for the retained session surface.
use std::rc::Rc;

use gpui_kit::{
    Context, InteractiveElement as _, IntoElement, ParentElement as _, Render, Styled as _, Window,
    canvas, component::StyledExt as _, div, prelude::FluentBuilder as _,
};
use octarium_ui_message as stream;

#[cfg(test)]
use super::transcript;
use super::{SessionPanel, image_viewer, stream_render};
use crate::theme::{self, MaterialTokens};

impl SessionPanel {
    /// Records the panel's actual bounds during prepaint and coalesces one
    /// follow-up frame when they no longer match the retained composition.
    ///
    /// The probe is an absolutely positioned canvas, so it adds no layout of its
    /// own. It shares [`PaneGeometry`] with the render pass rather than reaching
    /// back into the panel, and the follow-up asks for a redraw with
    /// `App::notify` instead of re-entering the entity while a frame is drawn.
    /// The refresh is requested only while the measurement disagrees with the
    /// last composition, so stable frames never schedule another one.
    fn pane_geometry_probe(&self, cx: &Context<Self>) -> impl IntoElement {
        let geometry = self.transcript.pane_geometry.clone();
        let entity_id = cx.entity_id();
        canvas(
            move |bounds, window, _cx| {
                let size = bounds.size;
                geometry.measured.set(Some(size));
                if geometry.composed.get() != Some(size)
                    && !geometry.refresh_scheduled.replace(true)
                {
                    let geometry = geometry.clone();
                    window.on_next_frame(move |_, cx| {
                        geometry.refresh_scheduled.set(false);
                        if geometry.composed.get() != geometry.measured.get() {
                            cx.notify(entity_id);
                        }
                    });
                }
            },
            |_, (), _, _| {},
        )
        .absolute()
        .size_full()
    }
}

impl Render for SessionPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        #[cfg(test)]
        let performance = self.resource.read(cx).performance();
        #[cfg(test)]
        let _sample = crate::resource::RenderSample::new(performance.clone());
        if self.active {
            self.resource.read(cx).record_active_render();
        }
        #[cfg(test)]
        if !self.active {
            performance
                .inactive_renders
                .set(performance.inactive_renders.get() + 1);
        }
        let tokens = MaterialTokens::current(cx);
        self.transcript.note_layout_metrics(window, cx);
        self.sync_work_timer(cx);
        self.sync_attachment_previews(cx);
        // Descendant list/motion invalidation reaches this shell in GPUI. Only
        // explicit panel/resource changes or geometry changes refresh the
        // retained transcript renderer and its composition inputs. The window
        // viewport stays fixed when the dock resizes this pane, so the retained
        // composition keys off the panel's own measured bounds; the viewport
        // only stands in until the first prepaint measurement arrives.
        let geometry_input = self
            .transcript
            .pane_geometry
            .measured
            .get()
            .unwrap_or_else(|| window.viewport_size());
        let geometry_changed = self.transcript.pane_geometry.composed.get() != Some(geometry_input);
        if geometry_changed {
            self.transcript.invalidate_pairing_layout();
        }
        let wheel_only = !self.transcript.render_inputs_dirty
            && !geometry_changed
            && !self.transcript.pairing_needs_sync(cx)
            && self.transcript.restore_request.is_none();
        self.transcript
            .pane_geometry
            .composed
            .set(Some(geometry_input));
        self.transcript.render_inputs_dirty = false;
        if !wheel_only {
            self.sync_rows(cx);
        }
        self.schedule_frame(window, cx);
        #[cfg(test)]
        if !wheel_only {
            self.transcript
                .layout_renders
                .set(self.transcript.layout_renders.get() + 1);
        }

        let resource = self.resource.clone();
        let mounts = resource.read(cx).mounts_conversation();

        let body = stream::render_conversation(
            {
                #[allow(unused_mut)]
                let mut value = stream::ConversationRender::new(
                    {
                        #[allow(unused_mut)]
                        let mut value = stream_render::TranscriptInput::new(
                            &self.transcript.scroller,
                            &self.transcript.activity_groups,
                            &self.transcript.geometry,
                            self.transcript.mount_revision,
                            &self.transcript.detail_scrolls,
                            &self.transcript.row_render_observer,
                        )
                        .with_work_timer(self.work_timer.clone())
                        .with_reading_geometry(&self.transcript.pane_geometry);
                        #[cfg(any(test, feature = "test-support"))]
                        {
                            value.rendered_rows = self.transcript.rendered_rows.clone();
                        }
                        value
                    },
                    &self.locale,
                    &self.focus_handle,
                    self.file_open_sink.as_ref(),
                    Self::transcript_events(cx),
                    self.transcript_disclosures(),
                    resource
                        .read(cx)
                        .settings()
                        .is_some_and(|settings| settings.operation.is_none()),
                    mounts,
                    !wheel_only,
                    &tokens,
                );
                value.file_images = self.file_images.as_ref();
                #[cfg(test)]
                {
                    value.performance =
                        transcript::stream_performance_observer(performance.clone());
                }
                value
            },
            window,
            cx,
        );
        let mut panel = div()
            .size_full()
            .min_w_0()
            .v_flex()
            // The panel is the positioning context for the image-viewer overlay,
            // which mounts above the transcript and composer.
            .relative()
            .child(self.pane_geometry_probe(cx))
            // This panel paints the dock card's bottom strip, so it owns the
            // card's bottom corners. GPUI clips with a rectangle only, so a
            // rounded ancestor background cannot round a child that paints over
            // it.
            .rounded_b(theme::shape::PANEL)
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::copy_details))
            .bg(tokens.surface)
            .text_color(tokens.on_surface)
            .when_some(self.render_notice(&tokens), |panel, notice| {
                panel.child(notice)
            })
            .child(body)
            .when_some(
                self.render_extension_dialog(&tokens, cx),
                |panel, dialog| panel.child(dialog),
            )
            .when_some(
                self.render_extension_widgets(&tokens, cx),
                |panel, widgets| panel.child(widgets),
            )
            .when_some(self.render_plan(&tokens, cx), |panel, plan| {
                panel.child(plan)
            })
            .when_some(
                self.render_permissions(&tokens, cx),
                |panel, permissions| panel.child(permissions),
            )
            .when_some(
                self.render_settings_confirmation(&tokens, cx),
                |panel, confirmation| panel.child(confirmation),
            )
            .child(self.render_composer(&tokens, window, cx));
        if let Some(viewer) = self.image_viewer.clone() {
            let close: image_viewer::ViewerClose = Rc::new(cx.listener(|panel, _, _, cx| {
                panel.image_viewer = None;
                cx.notify();
            }));
            panel = panel.child(image_viewer::render(&viewer, &tokens, &self.locale, close));
        }
        self.selection_scope.wrap(panel)
    }
}
