//! Reading surface: the selected session's header, transcript and input frame.
//!
//! The retained native composer is mounted once below the reading column;
//! model and layout updates change its proposal, not its native identity.

use nsh_core::prelude::*;

use super::{
    super::{
        shell::{
            layout::Layout,
            style::{ModernStyled, dimension, space, typography},
        },
        state::ViewState,
    },
    composer::panel::panel,
    message::message_row,
};
use crate::nsh::model::SessionRow;

/// The reading pane: one scrollable column, inserted by the Modern reading measure.
pub(crate) fn conversation(
    state: ViewState,
    layout: Layout,
    ui_font_family: Memo<Option<String>>,
) -> impl IntoElement {
    // Reactive reads are captured as `Memo`s: the layout itself is not `'static`.
    let inset = layout.inset;
    let short = layout.short;
    let available_height = signal(0.0_f32);
    let conversation_visible = layout.conversation_visible;
    let model = state.model;
    let selected = state.selected;
    let session = computed(move || {
        let key = selected.get()?;
        model.with(|model| model.sessions.iter().find(|row| row.key == key).cloned())
    });
    let rows = computed(move || {
        session
            .get()
            .map(|row| row.transcript.as_ref().clone())
            .unwrap_or_default()
    });
    let disclosures: super::message::Disclosures = signal(std::collections::HashMap::new());
    let namespaces = signal(std::collections::HashMap::new());
    effect(move || {
        let Some(session) = session.get() else { return };
        let Some(namespace) = session.transcript.first().map(|row| row.id.namespace()) else {
            // A temporarily empty projection is not proof of source retirement.
            return;
        };
        let previous = namespaces.with_untracked(|known| known.get(&session.key).copied());
        if previous != Some(namespace) {
            namespaces.update(|known| {
                known.insert(session.key.clone(), namespace);
            });
        }
        disclosures.update(|states| {
            states.retain(|id, _| {
                // Only this observed source's rows (or its replaced incarnation)
                // may retire state. Inactive sessions/workspaces remain untouched.
                if previous.is_some_and(|old| old != namespace && id.namespace() == old) {
                    return false;
                }
                id.namespace() != namespace
                    || super::message::find_row(&session.transcript, *id).is_some()
            })
        });
    });
    let source = computed(move || {
        session.get().map(|row| {
            let namespace = row
                .transcript
                .first()
                .map(|row| row.id.namespace())
                .or_else(|| namespaces.with(|known| known.get(&row.key).copied()));
            (row.key, row.incarnation, namespace)
        })
    });
    let follow_intents = signal(std::collections::HashMap::new());
    view()
        .flex_col()
        .flex_1()
        .min_w(px(0.0))
        .min_h(px(0.0))
        .h_full()
        .on_layout(move |bounds: &Bounds<Points>| {
            let height = bounds.size.height.0;
            if available_height.get_untracked() != height {
                available_height.set(height);
            }
        })
        .gap(px(space::SM))
        .p(px(space::SM))
        .modern_pane()
        .style_when(move || !conversation_visible.get(), |s| s.hidden())
        .child(header(session, inset))
        .child(each(
            move || source.get().into_iter().collect::<Vec<_>>(),
            |source| source.clone(),
            move |captured, _| {
                transcript(
                    captured.get_untracked(),
                    source,
                    rows,
                    disclosures,
                    follow_intents,
                    inset,
                )
            },
        ))
        .child(
            view()
                .flex_none()
                .min_w(px(0.0))
                .px(move || px(inset.get()))
                .child(panel(state, available_height, short, ui_font_family)),
        )
}

type ReadingSource = (octarium_api::SessionKey, Option<u64>, Option<u64>);

/// Scroll callbacks are owned by one complete source, independently of the
/// composer. Source replacement disposes queued callbacks on the old scroll.
fn transcript(
    captured: ReadingSource,
    source: Memo<Option<ReadingSource>>,
    rows: Memo<Vec<crate::nsh::controller::session::transcript::TranscriptRow>>,
    disclosures: super::message::Disclosures,
    intents: Signal<std::collections::HashMap<ReadingSource, bool>>,
    inset: Memo<f32>,
) -> impl IntoElement {
    let transcript_ref = element_ref();
    let last_offset = signal(Point::<Points>::default());
    let follow_source = captured.clone();
    // New sources follow initially; returning to a paused source never silently
    // resumes. These are intents only, not a claim of restored reading geometry.
    let follow = computed(move || {
        intents.with(|states| states.get(&follow_source).copied().unwrap_or(true))
    });
    let scroll_source = captured.clone();
    let layout_source = captured.clone();
    view()
        .flex_col().flex_1().min_h(px(0.0)).min_w(px(0.0))
        .child(scroll()
            .element_ref(&transcript_ref)
            .on_scroll(move |event: &nsh_core::element::ScrollEvent| {
                if source.get_untracked().as_ref() != Some(&scroll_source) { return; }
                // Size-only events during content growth must not pause follow.
                if last_offset.get_untracked() != event.offset {
                    let remaining = event.content_size.height.0 - event.size.height.0 - event.offset.y.0;
                    intents.update(|states| { states.insert(scroll_source.clone(), remaining <= space::LG); });
                    last_offset.set(event.offset);
                }
            })
            .flex_1().min_h(px(0.0)).min_w(px(0.0))
            .child(view().w_full().min_w(px(0.0))
                .on_layout(move |_: &Bounds<Points>| {
                    if source.get_untracked().as_ref() == Some(&layout_source) && follow.get_untracked() {
                        transcript_ref.scroll_to_end(false);
                    }
                })
                .px(move || px(inset.get()))
                .child(view().flex_col().w_full().max_w(px(dimension::READING_MAX)).mx(auto())
                    .min_w(px(0.0)).gap(px(space::SM))
                    .child(each(move || rows.get(), |row| row.id,
                        move |row, _| message_row(row, disclosures, rows))),
                ),
            ),
        )
        .child(view().flex_row().items_center().gap(px(space::SM)).px(move || px(inset.get()))
            .child(text("Copy source submits original text to the system clipboard; write result is unconfirmed.")
                .modern_secondary().flex_1().min_w(px(0.0)))
            .child(nsh_base::button()
                .style_when(move || follow.get(), |s| s.hidden())
                .on_press(move || {
                    if source.get_untracked().as_ref() == Some(&captured) {
                        intents.update(|states| { states.insert(captured.clone(), true); });
                        transcript_ref.scroll_to_end(false);
                    }
                })
                .child(text("Follow latest").modern_secondary())),
        )
}

fn header(session: Memo<Option<SessionRow>>, inset: Memo<f32>) -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .justify_between()
        .min_h(px(dimension::PANE_HEADER))
        .px(move || px(inset.get()))
        .gap(px(space::SM))
        .child(
            text(move || {
                session
                    .get()
                    .map(|row| row.title.clone())
                    .unwrap_or_else(|| "No session selected".to_owned())
            })
            .modern_type(typography::HEADING)
            .flex_1()
            .min_w(px(0.0)),
        )
        .child(
            text(move || {
                session
                    .get()
                    .map(|row| row.state.clone())
                    .unwrap_or_default()
            })
            .modern_secondary(),
        )
}
