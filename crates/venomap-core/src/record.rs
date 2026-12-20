use crate::constants::{RECORD_TIMEOUT_MAX_MS, RECORD_TIMEOUT_MS};
use crate::error::ErrorCode;
use crate::types::{Action, KeyId, KeyToken, Modifier, MouseTarget};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecordReason {
    Timeout,
    User,
    Disconnected,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecordOutcome {
    Recorded {
        /// The profile that was live when recording started.
        profile_id: String,
        key_id: KeyId,
        action: Action,
    },
    Cancelled {
        reason: RecordReason,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordSession {
    pub profile_id: String,
    pub key_id: KeyId,
    pub deadline_ms: u64,
}

#[derive(Debug, Clone, Default)]
pub struct Recorder {
    session: Option<RecordSession>,
    /// A session was dropped by a profile change, and the window has not
    /// been told yet.
    dropped: bool,
}

impl Recorder {
    pub fn start(
        &mut self,
        profile_id: String,
        key_id: KeyId,
        timeout_ms: Option<u64>,
        now_ms: u64,
    ) -> Result<(KeyId, u64), ErrorCode> {
        if self.session.is_some() {
            return Err(ErrorCode::RecordBusy);
        }
        let timeout = timeout_ms
            .unwrap_or(RECORD_TIMEOUT_MS)
            .min(RECORD_TIMEOUT_MAX_MS);
        let deadline_ms = now_ms + timeout;
        self.dropped = false;
        self.session = Some(RecordSession {
            profile_id,
            key_id,
            deadline_ms,
        });
        Ok((key_id, deadline_ms))
    }

    pub fn stop(&mut self) -> bool {
        self.session.take().is_some()
    }

    /// `live_id` is the live profile now. Recording for another one ends:
    /// the key pressed next would go to a profile no longer on the device.
    /// `poll` reports it.
    pub fn on_profile_applied(&mut self, live_id: &str) {
        if self
            .session
            .as_ref()
            .is_some_and(|session| session.profile_id != live_id)
        {
            self.session = None;
            self.dropped = true;
        }
    }

    /// A session that ended since the last call without a key: it ran out
    /// of time, or its profile was left.
    pub fn poll(&mut self, now_ms: u64) -> Option<RecordOutcome> {
        if std::mem::take(&mut self.dropped) {
            return Some(RecordOutcome::Cancelled {
                reason: RecordReason::User,
            });
        }
        let session = self.session.as_ref()?;
        if now_ms < session.deadline_ms {
            return None;
        }
        self.session = None;
        Some(RecordOutcome::Cancelled {
            reason: RecordReason::Timeout,
        })
    }

    pub fn submit_key(
        &mut self,
        key: KeyToken,
        modifiers: Vec<Modifier>,
    ) -> Result<RecordOutcome, ErrorCode> {
        let session = self.session.take().ok_or(ErrorCode::NotFound)?;
        Ok(RecordOutcome::Recorded {
            profile_id: session.profile_id,
            key_id: session.key_id,
            action: Action::Key { key, modifiers },
        })
    }

    pub fn submit_mouse(&mut self, target: MouseTarget) -> Result<RecordOutcome, ErrorCode> {
        let session = self.session.take().ok_or(ErrorCode::NotFound)?;
        Ok(RecordOutcome::Recorded {
            profile_id: session.profile_id,
            key_id: session.key_id,
            action: Action::Mouse { target },
        })
    }

    pub fn on_disconnect(&mut self) -> Option<RecordOutcome> {
        self.session.take()?;
        Some(RecordOutcome::Cancelled {
            reason: RecordReason::Disconnected,
        })
    }

    pub fn is_active(&self) -> bool {
        self.session.is_some()
    }

    pub fn session(&self) -> Option<&RecordSession> {
        self.session.as_ref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{KeyId, KeyToken};

    #[test]
    fn submit_completes() {
        let mut r = Recorder::default();
        r.start("default".into(), KeyId::Kp01, None, 0).unwrap();
        let out = r
            .submit_key(KeyToken::C, vec![crate::types::Modifier::Ctrl])
            .unwrap();
        match out {
            RecordOutcome::Recorded { key_id, action, .. } => {
                assert_eq!(key_id, KeyId::Kp01);
                assert!(matches!(action, crate::types::Action::Key { .. }));
            }
            _ => panic!("expected recorded"),
        }
        assert!(!r.is_active());
    }

    #[test]
    fn timeout_writes_nothing() {
        let mut r = Recorder::default();
        r.start("default".into(), KeyId::Kp01, Some(50), 0).unwrap();
        let out = r.poll(50).unwrap();
        assert!(matches!(
            out,
            RecordOutcome::Cancelled {
                reason: RecordReason::Timeout
            }
        ));
        assert!(!r.is_active());
    }

    #[test]
    fn stop_and_second_start() {
        let mut r = Recorder::default();
        r.start("default".into(), KeyId::Kp01, None, 0).unwrap();
        assert!(r.stop());
        assert!(r.poll(0).is_none());
        r.start("default".into(), KeyId::Kp02, None, 0).unwrap();
        assert_eq!(
            r.start("default".into(), KeyId::Kp03, None, 1).unwrap_err(),
            crate::error::ErrorCode::RecordBusy
        );
    }

    #[test]
    fn leaving_the_profile_ends_the_recording_and_says_so_once() {
        let mut r = Recorder::default();
        r.start("default".into(), KeyId::Kp01, None, 0).unwrap();
        r.on_profile_applied("default");
        assert!(r.is_active(), "the same profile applied again");
        r.on_profile_applied("dota-2");
        assert!(!r.is_active());
        assert!(matches!(r.poll(1), Some(RecordOutcome::Cancelled { .. })));
        assert!(r.poll(2).is_none());
    }

    #[test]
    fn submit_without_session_is_not_found() {
        let mut r = Recorder::default();
        assert_eq!(
            r.submit_key(KeyToken::A, vec![]).unwrap_err(),
            crate::error::ErrorCode::NotFound
        );
    }
}
