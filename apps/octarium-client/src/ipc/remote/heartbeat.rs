//! Advisory liveness of this physical lane, never workspace readiness.
//!
//! Missed Pong cannot yet terminate a lane: legacy daemon dispatch/writer
//! fairness is not bounded. One weak monitor and the existing unique reader
//! share this state; neither depends on window visibility or replays requests.
use super::*;

const IDLE: Duration = Duration::from_secs(15);
const ADMISSION: Duration = Duration::from_secs(2);
const RESPONSE: Duration = Duration::from_secs(10);
const SCHEDULER_GAP: Duration = Duration::from_secs(5);
const TICK: Duration = Duration::from_millis(100);

/// Receive-side evidence only; no variant grants workspace or mutation rights.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LinkHealth {
    Unverified,
    Responsive,
    Suspect,
    ControlCongested,
    Closed,
}

/// Bounded diagnostic state for one physical connection, not a session index.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LinkHealthSnapshot {
    pub health: LinkHealth,
    pub consecutive_misses: u32,
    pub last_round_trip: Option<Duration>,
}

struct Probe {
    nonce: [u8; 16],
    admitted: Instant,
    writing: bool,
    sent: Option<Instant>,
}

pub(super) struct Heartbeat {
    last_tick: Instant,
    last_received: Instant,
    retry_at: Instant,
    pending: Option<Probe>,
    snapshot: LinkHealthSnapshot,
}

impl Heartbeat {
    pub(super) fn new(now: Instant) -> Self {
        Self {
            last_tick: now,
            last_received: now,
            retry_at: now + IDLE,
            pending: None,
            snapshot: LinkHealthSnapshot {
                health: LinkHealth::Unverified,
                consecutive_misses: 0,
                last_round_trip: None,
            },
        }
    }

    fn tick(&mut self, now: Instant, nonce: [u8; 16]) -> Option<[u8; 16]> {
        if now.saturating_duration_since(self.last_tick) > SCHEDULER_GAP {
            // Sleep / scheduler suspension is not three missed live probes.
            self.pending = None;
            self.snapshot.health = LinkHealth::Unverified;
            self.snapshot.consecutive_misses = 0;
            self.retry_at = now;
        }
        self.last_tick = now;
        if let Some(probe) = &self.pending {
            let expired = match probe.sent {
                Some(sent) => now.saturating_duration_since(sent) >= RESPONSE,
                None => {
                    !probe.writing && now.saturating_duration_since(probe.admitted) >= ADMISSION
                }
            };
            if expired {
                self.snapshot.health = if probe.sent.is_none() {
                    LinkHealth::ControlCongested
                } else if self.last_received > probe.admitted {
                    LinkHealth::Responsive
                } else {
                    self.snapshot.consecutive_misses =
                        self.snapshot.consecutive_misses.saturating_add(1);
                    LinkHealth::Suspect
                };
                self.pending = None;
                // Remain bounded even when a legacy peer never echoes Pong.
                self.retry_at = now + IDLE;
            }
        }
        if self.pending.is_none() && now >= self.retry_at {
            self.pending = Some(Probe {
                nonce,
                admitted: now,
                writing: false,
                sent: None,
            });
            return Some(nonce);
        }
        None
    }

    #[cfg(test)]
    pub(super) fn queue_test_probe(&mut self, now: Instant, nonce: [u8; 16]) {
        *self = Self::new(now);
        self.retry_at = now;
        assert_eq!(self.tick(now, nonce), Some(nonce));
    }

    fn waiting_to_send(&self, nonce: &[u8; 16]) -> bool {
        self.pending
            .as_ref()
            .is_some_and(|probe| &probe.nonce == nonce && !probe.writing && probe.sent.is_none())
    }

    fn unsent(&mut self, now: Instant) -> Option<[u8; 16]> {
        let probe = self.pending.as_ref()?;
        if probe.writing || probe.sent.is_some() {
            return None;
        }
        if now.saturating_duration_since(probe.admitted) >= ADMISSION {
            self.blocked(now);
            return None;
        }
        let probe = self
            .pending
            .as_mut()
            .expect("the pending probe was validated");
        probe.writing = true;
        Some(probe.nonce)
    }

    fn sent(&mut self, nonce: &[u8; 16], now: Instant) {
        if let Some(probe) = &mut self.pending
            && &probe.nonce == nonce
        {
            probe.writing = false;
            probe.sent = Some(now);
        }
    }

    pub(super) fn received(&mut self, now: Instant) {
        self.last_received = now;
        self.retry_at = now + IDLE;
        self.snapshot.health = LinkHealth::Responsive;
        self.snapshot.consecutive_misses = 0;
    }

    pub(super) fn pong(&mut self, bytes: &[u8], now: Instant) {
        if let Some(probe) = &self.pending
            && bytes == probe.nonce
        {
            // Reader may win the race with send() returning to the monitor.
            self.snapshot.last_round_trip =
                probe.sent.map(|sent| now.saturating_duration_since(sent));
            self.pending = None;
            self.received(now);
        }
    }

    fn blocked(&mut self, now: Instant) {
        self.pending = None;
        self.snapshot.health = LinkHealth::ControlCongested;
        self.retry_at = now + IDLE;
    }
}

impl RemoteClient {
    /// Called only with exclusive physical writer ownership, including between
    /// business chunks. Never hold heartbeat state across transport IO: the
    /// unique reader may receive the Pong before send() returns.
    pub(super) fn send_pending_probe(
        &self,
        writer: &mut dyn Transport,
    ) -> Result<(), TransportError> {
        let nonce = self.heartbeat.lock_or_recover().unsent(Instant::now());
        let Some(nonce) = nonce else {
            return Ok(());
        };
        let frame = octarium_protocol::encode_payload(
            FrameKind::Ping,
            ChannelId::CONTROL,
            &nonce,
            &self.session.limits,
        );
        match frame {
            Ok(frame) => {
                send_frame(writer, &frame, octarium_transport::FRAME_WRITE_TIMEOUT)?;
                self.heartbeat
                    .lock_or_recover()
                    .sent(&nonce, Instant::now());
            }
            Err(_) => self.heartbeat.lock_or_recover().blocked(Instant::now()),
        }
        Ok(())
    }

    /// Diagnostic liveness of this exact lane; never certifies content freshness.
    pub fn link_health(&self) -> LinkHealthSnapshot {
        let mut snapshot = self.heartbeat.lock_or_recover().snapshot;
        if self.closed_reason().is_some() {
            snapshot.health = LinkHealth::Closed;
        }
        snapshot
    }
}

pub(super) fn spawn(client: &Arc<RemoteClient>) -> Result<(), RemoteError> {
    let weak = Arc::downgrade(client);
    thread::Builder::new()
        .name("octarium-client-heartbeat".into())
        .spawn(move || {
            let mut reported = LinkHealth::Unverified;
            loop {
                thread::sleep(TICK);
                let Some(client) = weak.upgrade() else {
                    return;
                };
                if client.closed_reason().is_some() {
                    return;
                }
                let snapshot = client.link_health();
                if snapshot.health != reported {
                    crate::logging::heartbeat_degraded(
                        client.server(),
                        snapshot.health,
                        snapshot.consecutive_misses,
                    );
                    reported = snapshot.health;
                }
                let now = Instant::now();
                let mut state = client.heartbeat.lock_or_recover();
                let due = (state.pending.is_none() && now >= state.retry_at)
                    || now.saturating_duration_since(state.last_tick) > SCHEDULER_GAP;
                let mut nonce = [0; 16];
                if due && getrandom::fill(&mut nonce).is_err() {
                    state.last_tick = now;
                    state.blocked(now);
                    continue;
                }
                let probe = state.tick(now, nonce);
                drop(state);
                let Some(nonce) = probe else {
                    continue;
                };
                // Never block the reader or wait indefinitely behind business IO.
                // Missing writer admission is congestion, not peer death.
                let deadline = Instant::now() + ADMISSION;
                loop {
                    if client.closed_reason().is_some() {
                        return;
                    }
                    // A business batch can send this probe on our behalf at
                    // a complete-frame boundary. Do not duplicate it or clear
                    // its response deadline while waiting for the writer.
                    if !client.heartbeat.lock_or_recover().waiting_to_send(&nonce) {
                        break;
                    }
                    if let Ok(mut writer) = client.writer.try_lock() {
                        if client.closed_reason().is_some() {
                            return;
                        }
                        if client.send_pending_probe(writer.as_mut()).is_err() {
                            client.record_write_failure();
                            drop(writer);
                            client.disconnect("heartbeat transport write failed");
                            return;
                        }
                        break;
                    }
                    if Instant::now() >= deadline {
                        let mut state = client.heartbeat.lock_or_recover();
                        if state.waiting_to_send(&nonce) {
                            state.blocked(Instant::now());
                        }
                        break;
                    }
                    thread::sleep(Duration::from_millis(5));
                }
            }
        })
        .map(|_| ())
        .map_err(|error| RemoteError::Closed(format!("starting heartbeat failed: {error}")))
}

#[cfg(test)]
mod tests;
