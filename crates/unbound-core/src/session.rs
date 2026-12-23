use serde::{Deserialize, Serialize};
use tokio_util::sync::CancellationToken;

/// Lifecycle states for a full-duplex Unbound session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SessionState {
    Idle,
    Listening,
    Speculating,
    Acting,
    AwaitingApproval,
    Interrupted,
}

/// Events driving the `SessionController` state machine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SessionEvent {
    UserSpeechStart,
    IntentDetected,
    ActionStarted,
    ApprovalRequired,
    ApprovalGranted,
    ApprovalDenied,
    ActionCompleted,
    HumanPreempt { reason: String },
    Reset,
}

/// Owns the session state machine and active `CancellationToken` so human preemption
/// can immediately abort all in-flight inference and action tasks.
#[derive(Debug)]
pub struct SessionController {
    state: SessionState,
    active_token: CancellationToken,
    interruption_count: u64,
    last_preempt_reason: Option<String>,
}

impl Default for SessionController {
    fn default() -> Self {
        Self::new()
    }
}

impl SessionController {
    pub fn new() -> Self {
        Self {
            state: SessionState::Idle,
            active_token: CancellationToken::new(),
            interruption_count: 0,
            last_preempt_reason: None,
        }
    }

    pub fn state(&self) -> SessionState {
        self.state
    }

    pub fn active_token(&self) -> CancellationToken {
        self.active_token.clone()
    }

    pub fn interruption_count(&self) -> u64 {
        self.interruption_count
    }

    pub fn last_preempt_reason(&self) -> Option<&str> {
        self.last_preempt_reason.as_deref()
    }

    /// Processes a session event and returns the new `SessionState`.
    pub fn handle_event(&mut self, event: SessionEvent) -> SessionState {
        match event {
            SessionEvent::HumanPreempt { reason } => {
                // Immediately cancel all tasks holding the current turn token, then rotate.
                self.active_token.cancel();
                self.active_token = CancellationToken::new();
                self.interruption_count += 1;
                self.last_preempt_reason = Some(reason);
                self.state = SessionState::Interrupted;
            }
            SessionEvent::Reset => {
                self.active_token.cancel();
                self.active_token = CancellationToken::new();
                self.state = SessionState::Idle;
            }
            SessionEvent::UserSpeechStart => {
                if matches!(self.state, SessionState::Idle | SessionState::Interrupted) {
                    self.state = SessionState::Listening;
                }
            }
            SessionEvent::IntentDetected => {
                if self.state == SessionState::Listening {
                    self.state = SessionState::Speculating;
                }
            }
            SessionEvent::ActionStarted => {
                if matches!(
                    self.state,
                    SessionState::Listening | SessionState::Speculating
                ) {
                    self.state = SessionState::Acting;
                }
            }
            SessionEvent::ApprovalRequired => {
                if matches!(self.state, SessionState::Speculating | SessionState::Acting) {
                    self.state = SessionState::AwaitingApproval;
                }
            }
            SessionEvent::ApprovalGranted => {
                if self.state == SessionState::AwaitingApproval {
                    self.state = SessionState::Acting;
                }
            }
            SessionEvent::ApprovalDenied => {
                if self.state == SessionState::AwaitingApproval {
                    self.active_token.cancel();
                    self.active_token = CancellationToken::new();
                    self.state = SessionState::Idle;
                }
            }
            SessionEvent::ActionCompleted => {
                if self.state == SessionState::Acting {
                    self.state = SessionState::Idle;
                }
            }
        }
        self.state
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transitions_through_speculative_and_approval_flow() {
        let mut ctrl = SessionController::new();
        assert_eq!(ctrl.state(), SessionState::Idle);
        assert_eq!(
            ctrl.handle_event(SessionEvent::UserSpeechStart),
            SessionState::Listening
        );
        assert_eq!(
            ctrl.handle_event(SessionEvent::IntentDetected),
            SessionState::Speculating
        );
        assert_eq!(
            ctrl.handle_event(SessionEvent::ApprovalRequired),
            SessionState::AwaitingApproval
        );
        assert_eq!(
            ctrl.handle_event(SessionEvent::ApprovalGranted),
            SessionState::Acting
        );
        assert_eq!(
            ctrl.handle_event(SessionEvent::ActionCompleted),
            SessionState::Idle
        );
    }

    #[test]
    fn human_preempt_cancels_active_token_immediately_and_rotates() {
        let mut ctrl = SessionController::new();
        ctrl.handle_event(SessionEvent::UserSpeechStart);
        ctrl.handle_event(SessionEvent::ActionStarted);

        let token_before = ctrl.active_token();
        assert!(!token_before.is_cancelled());

        let state = ctrl.handle_event(SessionEvent::HumanPreempt {
            reason: "physical_mouse_move".to_owned(),
        });
        assert_eq!(state, SessionState::Interrupted);
        assert!(token_before.is_cancelled());
        assert_eq!(ctrl.interruption_count(), 1);
        assert_eq!(ctrl.last_preempt_reason(), Some("physical_mouse_move"));

        let token_after = ctrl.active_token();
        assert!(!token_after.is_cancelled());

        assert_eq!(
            ctrl.handle_event(SessionEvent::UserSpeechStart),
            SessionState::Listening
        );
    }
}
