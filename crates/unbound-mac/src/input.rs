use serde::{Deserialize, Serialize};
use thiserror::Error;
use unbound_core::{ScreenPoint, ScrollDirection};

/// Custom `CGEventSourceUserData` tag attached to all synthetic events emitted by Unbound
/// so the passive `CGEventTap` ignores its own input and only preempts on physical human input.
pub const UNBOUND_EVENT_SOURCE_TAG: i64 = 0x554E_424E_4401;

#[derive(Debug, Error)]
pub enum InputError {
    #[error("input monitoring permission denied")]
    PermissionDenied,
    #[error("native input injection error: {0}")]
    Platform(String),
}

/// Reason why human preemption was triggered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PreemptReason {
    PhysicalMouseMove,
    PhysicalKeyPress,
    DoubleEscape,
}

/// Passive input event observed by the OS event tap.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PhysicalInputEvent {
    MouseMoved {
        source_tag: i64,
    },
    KeyDown {
        keycode: u16,
        is_escape: bool,
        timestamp_ms: u64,
        source_tag: i64,
    },
}

/// Detects physical human input and double-Escape emergency stops while ignoring
/// Unbound's own tagged synthetic events.
#[derive(Debug, Clone)]
pub struct HumanPreemptDetector {
    double_esc_window_ms: u64,
    last_escape_ms: Option<u64>,
}

impl Default for HumanPreemptDetector {
    fn default() -> Self {
        Self::new(400)
    }
}

impl HumanPreemptDetector {
    pub fn new(double_esc_window_ms: u64) -> Self {
        Self {
            double_esc_window_ms,
            last_escape_ms: None,
        }
    }

    pub fn observe(&mut self, event: PhysicalInputEvent) -> Option<PreemptReason> {
        match event {
            PhysicalInputEvent::MouseMoved { source_tag } => {
                if source_tag == UNBOUND_EVENT_SOURCE_TAG {
                    return None;
                }
                Some(PreemptReason::PhysicalMouseMove)
            }
            PhysicalInputEvent::KeyDown {
                is_escape,
                timestamp_ms,
                source_tag,
                ..
            } => {
                if source_tag == UNBOUND_EVENT_SOURCE_TAG {
                    return None;
                }
                if is_escape {
                    let is_double = self.last_escape_ms.is_some_and(|prev| {
                        timestamp_ms.saturating_sub(prev) <= self.double_esc_window_ms
                    });
                    if is_double {
                        self.last_escape_ms = None;
                        return Some(PreemptReason::DoubleEscape);
                    }
                    self.last_escape_ms = Some(timestamp_ms);
                    return Some(PreemptReason::PhysicalKeyPress);
                }
                self.last_escape_ms = None;
                Some(PreemptReason::PhysicalKeyPress)
            }
        }
    }
}

/// Platform abstraction for synthetic `CGEvent` injection tagged with `UNBOUND_EVENT_SOURCE_TAG`.
pub trait InputInjector: Send + Sync {
    fn click(&self, point: ScreenPoint, double: bool) -> Result<(), InputError>;
    fn type_text(&self, text: &str) -> Result<(), InputError>;
    fn key_chord(&self, modifiers: &[String], key: &str) -> Result<(), InputError>;
    fn scroll(&self, direction: ScrollDirection, amount: i32) -> Result<(), InputError>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ignores_synthetic_events_with_unbound_tag() {
        let mut detector = HumanPreemptDetector::default();
        assert!(
            detector
                .observe(PhysicalInputEvent::MouseMoved {
                    source_tag: UNBOUND_EVENT_SOURCE_TAG
                })
                .is_none()
        );
        assert!(
            detector
                .observe(PhysicalInputEvent::KeyDown {
                    keycode: 53,
                    is_escape: true,
                    timestamp_ms: 100,
                    source_tag: UNBOUND_EVENT_SOURCE_TAG
                })
                .is_none()
        );
    }

    #[test]
    fn detects_physical_preemption_and_double_escape_window() {
        let mut detector = HumanPreemptDetector::new(400);

        assert_eq!(
            detector.observe(PhysicalInputEvent::MouseMoved { source_tag: 0 }),
            Some(PreemptReason::PhysicalMouseMove)
        );
        assert_eq!(
            detector.observe(PhysicalInputEvent::KeyDown {
                keycode: 53,
                is_escape: true,
                timestamp_ms: 1000,
                source_tag: 0,
            }),
            Some(PreemptReason::PhysicalKeyPress)
        );
        // Second escape within 400ms triggers DoubleEscape emergency stop.
        assert_eq!(
            detector.observe(PhysicalInputEvent::KeyDown {
                keycode: 53,
                is_escape: true,
                timestamp_ms: 1350,
                source_tag: 0,
            }),
            Some(PreemptReason::DoubleEscape)
        );
        // Next escape outside window starts a fresh window.
        assert_eq!(
            detector.observe(PhysicalInputEvent::KeyDown {
                keycode: 53,
                is_escape: true,
                timestamp_ms: 2000,
                source_tag: 0,
            }),
            Some(PreemptReason::PhysicalKeyPress)
        );
        assert_eq!(
            detector.observe(PhysicalInputEvent::KeyDown {
                keycode: 53,
                is_escape: true,
                timestamp_ms: 2500,
                source_tag: 0,
            }),
            Some(PreemptReason::PhysicalKeyPress)
        );
    }
}
