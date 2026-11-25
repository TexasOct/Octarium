//! Composer-to-transcript floating flight animation on confirmed message send.
use std::{
    cell::RefCell,
    collections::HashMap,
    rc::Rc,
    time::{Duration, Instant},
};

use nsh_core::prelude::*;
use octarium_api::SessionKey;
use octarium_sync::PoisonExt;
use octarium_ui_message::view::SendFlightHost;
use octarium_ui_theme::style::{self, ColorRole, ModernStyled, dimension, typography};

use crate::nsh::window::{ViewState, session::hosts::SessionHost};

const FLIGHT_TO_TARGET_MS: f32 = 340.0;
const FLIGHT_OUT_MS: f32 = 320.0;
const OUT_RISE_DISTANCE: f32 = 96.0;
const TARGET_WAIT_FRAMES: usize = 10;

#[derive(Clone, PartialEq)]
struct FlightVisual {
    x: f32,
    y: f32,
    exact_width: Option<f32>,
    max_width: f32,
    scale: f32,
    opacity: f32,
    text: String,
    image_count: usize,
}

#[derive(Clone)]
struct PendingSnapshot {
    text: String,
    image_count: usize,
}

#[derive(Clone, Copy)]
pub(super) struct SendFlight {
    pub host: SendFlightHost,
    card_refs: Signal<HashMap<SessionKey, ElementRef>>,
    overlay: Signal<Option<FlightVisual>>,
    active_task: ReadSignal<Rc<RefCell<Option<nsh_core::element::Spawned<()>>>>>,
}

impl SendFlight {
    pub(super) fn new(
        state: ViewState,
        stage_ref: ElementRef,
        list_ref: ElementRef,
        hosts: Memo<Vec<SessionHost>>,
        session_key: Memo<Option<SessionKey>>,
        reading_visible: Memo<bool>,
    ) -> Self {
        let host = SendFlightHost {
            hidden_row: signal(None),
            latest_user_bubble: signal(None),
            expecting_fresh_user: signal(false),
        };
        let card_refs: Signal<HashMap<SessionKey, ElementRef>> =
            signal_with(HashMap::new(), SignalEquals::Never);
        let overlay = signal_with(None, SignalEquals::Never);
        let active_task_cell: Rc<RefCell<Option<nsh_core::element::Spawned<()>>>> = Rc::default();
        let cleanup_task = Rc::clone(&active_task_cell);
        cleanup(move || {
            if let Some(handle) = cleanup_task.borrow_mut().take() {
                handle.cancel();
            }
        });
        let active_task = signal_with(active_task_cell, SignalEquals::Never).read_only();

        let flight = Self {
            host,
            card_refs,
            overlay,
            active_task,
        };

        // Reset hidden/expecting state when switching sessions.
        let prev_key = RefCell::new(session_key.get_untracked());
        effect(move || {
            let current = session_key.get();
            if *prev_key.borrow() != current {
                *prev_key.borrow_mut() = current;
                flight.cancel_active();
                if state.first_prompt_flight.get_untracked().is_none() {
                    host.expecting_fresh_user.set(false);
                }
            }
        });

        // Observe active session composer send lifecycle (subsequent sends and
        // first send in an empty session).
        let snapshots: Rc<RefCell<HashMap<SessionKey, PendingSnapshot>>> = Rc::default();
        let last_confirmed: Rc<RefCell<HashMap<SessionKey, u64>>> = Rc::default();
        let was_pending: Rc<RefCell<HashMap<SessionKey, bool>>> = Rc::default();
        let observed_hosts = hosts;
        let observed_key = session_key;
        let observed_flight = flight;
        let observed_stage = stage_ref.clone();
        let observed_list = list_ref.clone();

        effect(move || {
            let Some(active_key) = observed_key.get() else {
                return;
            };
            let current_host = observed_hosts.with(|list| {
                list.iter()
                    .find(|item| item.id.key == active_key)
                    .cloned()
            });
            let Some(current_host) = current_host else {
                return;
            };
            let composer = &current_host.composer;
            let pending = composer.send_pending();
            let confirmed = composer.confirmed_sends();
            let current_row = composer.current().get();

            let prev_confirmed = last_confirmed
                .borrow()
                .get(&active_key)
                .copied()
                .unwrap_or(confirmed);
            last_confirmed.borrow_mut().insert(active_key.clone(), confirmed);

            let prev_pending = was_pending
                .borrow()
                .get(&active_key)
                .copied()
                .unwrap_or(false);
            was_pending.borrow_mut().insert(active_key.clone(), pending);

            if pending {
                host.expecting_fresh_user.set(true);
                if let Some(row) = &current_row {
                    let text = row.composer.text.clone();
                    let image_count = row.composer.images.len() + row.composer.files.len();
                    if !text.trim().is_empty() || image_count > 0 {
                        snapshots
                            .borrow_mut()
                            .insert(active_key.clone(), PendingSnapshot { text, image_count });
                    }
                }
            }

            if confirmed > prev_confirmed {
                let snapshot = snapshots.borrow_mut().remove(&active_key).or_else(|| {
                    current_row.as_ref().map(|row| PendingSnapshot {
                        text: row.composer.text.clone(),
                        image_count: row.composer.images.len() + row.composer.files.len(),
                    })
                });
                if let Some(snapshot) = snapshot
                    && (!snapshot.text.trim().is_empty() || snapshot.image_count > 0)
                    && reading_visible.get_untracked()
                {
                    let card = card_refs
                        .with_untracked(|map| map.get(&active_key).cloned());
                    observed_flight.launch(
                        observed_stage.clone(),
                        observed_list.clone(),
                        card,
                        snapshot.text,
                        snapshot.image_count,
                    );
                } else {
                    host.expecting_fresh_user.set(false);
                }
            } else if prev_pending
                && !pending
                && state.first_prompt_flight.get_untracked().is_none()
            {
                // Send was cancelled or refused without confirmation.
                snapshots.borrow_mut().remove(&active_key);
                host.expecting_fresh_user.set(false);
            }
        });

        // Observe LocalDraft -> Workspace first-prompt delivery receipt.
        let first_task: Rc<RefCell<Option<nsh_core::element::Spawned<()>>>> = Rc::default();
        let cleanup_first = Rc::clone(&first_task);
        cleanup(move || {
            if let Some(handle) = cleanup_first.borrow_mut().take() {
                handle.cancel();
            }
        });
        let first_flight = flight;
        let first_stage = stage_ref;
        let first_list = list_ref;
        effect(move || {
            let Some(pending) = state.first_prompt_flight.get() else {
                return;
            };
            host.expecting_fresh_user.set(true);
            if !reading_visible.get() {
                return;
            }
            if first_task.borrow().is_some() {
                return;
            }
            let receipt = pending.receipt.clone();
            let text = pending.text.clone();
            let image_count = pending.image_count;
            let slot = Rc::clone(&first_task);
            let handle = spawn(async move {
                loop {
                    let outcome = *receipt.lock_or_recover();
                    match outcome {
                        Some(true) => {
                            *slot.borrow_mut() = None;
                            state.first_prompt_flight.set(None);
                            let card = session_key.get_untracked().and_then(|key| {
                                card_refs.with_untracked(|map| map.get(&key).cloned())
                            });
                            first_flight.launch(
                                first_stage.clone(),
                                first_list.clone(),
                                card,
                                text,
                                image_count,
                            );
                            break;
                        }
                        Some(false) => {
                            *slot.borrow_mut() = None;
                            state.first_prompt_flight.set(None);
                            host.expecting_fresh_user.set(false);
                            break;
                        }
                        None => {
                            nsh_core::element::timer(Duration::from_millis(16)).await;
                        }
                    }
                }
            });
            *first_task.borrow_mut() = Some(handle);
        });

        flight
    }

    pub(super) fn register_card(self, key: SessionKey, card_ref: ElementRef) {
        self.card_refs.update(|map| {
            map.insert(key, card_ref);
        });
    }

    pub(super) fn overlay_view(self) -> impl IntoElement {
        each(
            move || self.overlay.get().into_iter().collect::<Vec<_>>(),
            |_| 0u8,
            move |visual, _| {
                view()
                    .absolute()
                    .z_index(10)
                    .left(move || px(visual.get().x))
                    .top(move || px(visual.get().y))
                    .max_w(move || px(visual.get().max_width))
                    .style_with(move |s| {
                        let v = visual.get();
                        let s = if let Some(w) = v.exact_width {
                            s.w(px(w))
                        } else {
                            s.w(auto())
                        };
                        s.scale(v.scale).opacity(v.opacity)
                    })
                    .px(px(dimension::USER_MESSAGE_INSET_X))
                    .py(px(dimension::USER_MESSAGE_INSET_Y))
                    .bg(style::color(ColorRole::UserMessage))
                    .border(px(dimension::BORDER))
                    .border_color(style::color(ColorRole::UserMessageBorder))
                    .text_color(style::color(ColorRole::Text))
                    .rounded_tl(px(16.0))
                    .rounded_tr(px(16.0))
                    .rounded_bl(px(16.0))
                    .rounded_br(px(5.0))
                    .modern_type(typography::BODY)
                    .accessibility_elements_hidden(true)
                    .child(
                        view()
                            .flex_col()
                            .min_w(px(0.0))
                            .gap(px(4.0))
                            .child(
                                text(move || visual.get().text)
                                    .modern_type(typography::BODY)
                                    .text_color(style::color(ColorRole::Text))
                                    .style_when(
                                        move || visual.get().text.is_empty(),
                                        |s| s.hidden(),
                                    ),
                            )
                            .child(
                                view()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(4.0))
                                    .style_when(
                                        move || visual.get().image_count == 0,
                                        |s| s.hidden(),
                                    )
                                    .child(
                                        style::icon("paperclip")
                                            .w(px(13.0))
                                            .h(px(13.0))
                                            .text_color(style::color(ColorRole::Muted)),
                                    )
                                    .child(
                                        text(move || {
                                            let count = visual.get().image_count;
                                            format!("{count}")
                                        })
                                        .modern_secondary()
                                        .text_color(style::color(ColorRole::Muted)),
                                    ),
                            ),
                    )
            },
        )
    }

    fn cancel_active(self) {
        self.active_task.with_untracked(|slot| {
            if let Some(handle) = slot.borrow_mut().take() {
                handle.cancel();
            }
        });
        self.overlay.set(None);
        self.host.hidden_row.set(None);
        self.host.latest_user_bubble.set(None);
    }

    fn launch(
        self,
        stage_ref: ElementRef,
        list_ref: ElementRef,
        card_ref: Option<ElementRef>,
        text: String,
        image_count: usize,
    ) {
        self.cancel_active();
        if reduce_motion() {
            self.host.expecting_fresh_user.set(false);
            return;
        }
        let host = self.host;
        let overlay = self.overlay;
        let task_holder = self.active_task;
        let handle = spawn(async move {
            // Allow newly mounted user_message bubble 1..N frames to register
            // its ElementRef when transcript rows land alongside delivery.
            for _ in 0..TARGET_WAIT_FRAMES {
                if host.latest_user_bubble.get_untracked().is_some() {
                    break;
                }
                nsh_core::element::timer(Duration::from_millis(16)).await;
            }

            let Some(stage) = stage_ref.measure().await else {
                host.hidden_row.set(None);
                host.expecting_fresh_user.set(false);
                return;
            };
            let list = list_ref.measure().await;
            let composer = match card_ref {
                Some(ref r) => r.measure().await,
                None => None,
            };
            let target = if let Some((row_id, bubble_ref)) = host.latest_user_bubble.get_untracked()
            {
                bubble_ref.measure().await.map(|m| (row_id, m))
            } else {
                None
            };

            let list_top = list.as_ref().map_or(stage.page.y.0, |m| m.page.y.0);
            let list_bottom = list.as_ref().map_or(
                stage.page.y.0 + stage.frame.size.height.0,
                |m| m.page.y.0 + m.frame.size.height.0,
            );
            let target_visible = target.filter(|(_, m)| {
                m.frame.size.height.0 > 0.0
                    && m.page.y.0 + m.frame.size.height.0 >= list_top - 12.0
                    && m.page.y.0 <= list_bottom + 24.0
            });

            let (comp_x, comp_y, comp_w) = match composer {
                Some(c) if c.frame.size.width.0 > 0.0 => (
                    c.page.x.0 - stage.page.x.0,
                    c.page.y.0 - stage.page.y.0,
                    c.frame.size.width.0,
                ),
                _ => (
                    dimension::READING_INSET_X,
                    (stage.frame.size.height.0 - 110.0).max(40.0),
                    (stage.frame.size.width.0 - dimension::READING_INSET_X * 2.0)
                        .min(dimension::READING_MAX)
                        .max(200.0),
                ),
            };

            if let Some((row_id, m)) = target_visible {
                host.hidden_row.set(Some(row_id));
                let target_x = m.page.x.0 - stage.page.x.0;
                let target_y = m.page.y.0 - stage.page.y.0;
                let target_w = m.frame.size.width.0;
                let start_y = (comp_y - 8.0).max(target_y);
                let start_x =
                    target_x + (comp_x + comp_w * 0.5 - (target_x + target_w * 0.5)) * 0.14;
                let started = Instant::now();

                loop {
                    let elapsed_ms = started.elapsed().as_secs_f32() * 1000.0;
                    let t = (elapsed_ms / FLIGHT_TO_TARGET_MS).clamp(0.0, 1.0);
                    let ease = 1.0 - (1.0 - t).powi(3);
                    let x = start_x + (target_x - start_x) * ease;
                    let y = start_y + (target_y - start_y) * ease;
                    let scale = 0.93 + 0.07 * ease;
                    let opacity = (0.25 + (t / 0.22) * 0.75).clamp(0.25, 1.0);

                    overlay.set(Some(FlightVisual {
                        x,
                        y,
                        exact_width: Some(target_w),
                        max_width: target_w,
                        scale,
                        opacity,
                        text: text.clone(),
                        image_count,
                    }));

                    if t >= 1.0 {
                        batch(|| {
                            overlay.set(None);
                            host.hidden_row.set(None);
                            host.latest_user_bubble.set(None);
                            host.expecting_fresh_user.set(false);
                        });
                        break;
                    }
                    nsh_core::element::timer(Duration::from_millis(16)).await;
                }
            } else {
                // Out of viewport: do not hide any row; float gently upward out
                // of the composer and fade away.
                batch(|| {
                    host.hidden_row.set(None);
                    host.latest_user_bubble.set(None);
                    host.expecting_fresh_user.set(false);
                });
                let max_w = (comp_w * dimension::USER_MESSAGE_FRACTION)
                    .min(420.0)
                    .max(120.0);
                let start_x = comp_x + comp_w - max_w;
                let start_y = comp_y - 8.0;
                let end_y = start_y - OUT_RISE_DISTANCE;
                let started = Instant::now();

                loop {
                    let elapsed_ms = started.elapsed().as_secs_f32() * 1000.0;
                    let t = (elapsed_ms / FLIGHT_OUT_MS).clamp(0.0, 1.0);
                    let ease = 1.0 - (1.0 - t).powi(3);
                    let y = start_y + (end_y - start_y) * ease;
                    let scale = 0.95 + 0.05 * ease;
                    let opacity = if t < 0.2 {
                        0.35 + (t / 0.2) * 0.60
                    } else {
                        0.95 * (1.0 - ((t - 0.2) / 0.8).powi(2))
                    };

                    overlay.set(Some(FlightVisual {
                        x: start_x,
                        y,
                        exact_width: None,
                        max_width: max_w,
                        scale,
                        opacity: opacity.max(0.0),
                        text: text.clone(),
                        image_count,
                    }));

                    if t >= 1.0 {
                        overlay.set(None);
                        break;
                    }
                    nsh_core::element::timer(Duration::from_millis(16)).await;
                }
            }

            task_holder.with_untracked(|slot| {
                slot.borrow_mut().take();
            });
        });

        task_holder.with_untracked(|slot| {
            *slot.borrow_mut() = Some(handle);
        });
    }
}
