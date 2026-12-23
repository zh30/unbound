use serde::{Deserialize, Serialize};

use crate::action::{ActionContext, DesktopAction};

/// Outcome of passing a proposed desktop action through `SafetyGate`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SafetyDecision {
    Allow,
    RequireConfirmation { reason: String },
    HardBlock { reason: String },
}

/// Configurable policy parameters for Unbound's safety gate.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SafetyPolicy {
    pub protected_bundle_prefixes: Vec<String>,
    pub blocked_shell_patterns: Vec<String>,
    pub sensitive_title_keywords: Vec<String>,
}

impl Default for SafetyPolicy {
    fn default() -> Self {
        Self {
            protected_bundle_prefixes: vec![
                "com.1password.".to_owned(),
                "com.agilebits.onepassword".to_owned(),
                "com.apple.keychainaccess".to_owned(),
                "com.bitwarden.".to_owned(),
                "com.lastpass.".to_owned(),
            ],
            blocked_shell_patterns: vec![
                "rm -rf".to_owned(),
                "sudo ".to_owned(),
                "mkfs".to_owned(),
                "dd if=".to_owned(),
            ],
            sensitive_title_keywords: vec![
                "mail".to_owned(),
                "messages".to_owned(),
                "wechat".to_owned(),
                "微信".to_owned(),
                "bank".to_owned(),
                "payment".to_owned(),
                "checkout".to_owned(),
                "支付".to_owned(),
                "删除".to_owned(),
                "trash".to_owned(),
            ],
        }
    }
}

/// Two-tier safety gate enforcing hard blocks on secrets/destructive ops and
/// local confirmation prompts on irreversible actions.
#[derive(Debug, Clone, Default)]
pub struct SafetyGate {
    policy: SafetyPolicy,
}

impl SafetyGate {
    pub fn new(policy: SafetyPolicy) -> Self {
        Self { policy }
    }

    pub fn evaluate(&self, action: &DesktopAction, ctx: &ActionContext) -> SafetyDecision {
        // Emergency stop, undo, scroll, and launching/focusing apps are always safe.
        match action {
            DesktopAction::Stop
            | DesktopAction::Undo
            | DesktopAction::Scroll { .. }
            | DesktopAction::OpenApp { .. }
            | DesktopAction::FocusApp { .. } => return SafetyDecision::Allow,
            _ => {}
        }

        // Hard-block typing or key chords inside password fields, secure input, or password managers.
        let is_input_action = matches!(
            action,
            DesktopAction::TypeText { .. } | DesktopAction::KeyChord { .. }
        );
        if is_input_action && (ctx.target_is_password_field || ctx.target_is_secure_input) {
            return SafetyDecision::HardBlock {
                reason: "Refusing to send input into a password field or Secure Input mode."
                    .to_owned(),
            };
        }

        if let Some(bundle_id) = &ctx.active_app_bundle_id
            && self.is_protected_bundle(bundle_id)
        {
            return SafetyDecision::HardBlock {
                reason: format!("Active app '{bundle_id}' is protected by safety policy."),
            };
        }

        match action {
            DesktopAction::RunShell { command } => {
                let lower = command.to_lowercase();
                if let Some(pattern) = self
                    .policy
                    .blocked_shell_patterns
                    .iter()
                    .find(|p| lower.contains(p.as_str()))
                {
                    return SafetyDecision::HardBlock {
                        reason: format!("Shell command matches blocked pattern '{pattern}'."),
                    };
                }
                SafetyDecision::RequireConfirmation {
                    reason: "Executing a shell command requires local confirmation.".to_owned(),
                }
            }
            DesktopAction::DeleteItem { description } => SafetyDecision::RequireConfirmation {
                reason: format!("Deleting item requires confirmation: {description}"),
            },
            DesktopAction::SendMessage { recipient, .. } => SafetyDecision::RequireConfirmation {
                reason: format!("Sending a message to '{recipient}' requires confirmation."),
            },
            DesktopAction::ApprovePayment { description } => SafetyDecision::RequireConfirmation {
                reason: format!("Payment action requires confirmation: {description}"),
            },
            DesktopAction::KeyChord { modifiers, key } => {
                if self.is_sensitive_key_chord(modifiers, key, ctx) {
                    SafetyDecision::RequireConfirmation {
                        reason: format!(
                            "Shortcut {:?}+{} in sensitive context requires confirmation.",
                            modifiers, key
                        ),
                    }
                } else {
                    SafetyDecision::Allow
                }
            }
            DesktopAction::Click { .. } | DesktopAction::TypeText { .. } => SafetyDecision::Allow,
            DesktopAction::Stop
            | DesktopAction::Undo
            | DesktopAction::Scroll { .. }
            | DesktopAction::OpenApp { .. }
            | DesktopAction::FocusApp { .. } => unreachable!("handled above"),
        }
    }

    fn is_protected_bundle(&self, bundle_id: &str) -> bool {
        let lower = bundle_id.to_lowercase();
        self.policy
            .protected_bundle_prefixes
            .iter()
            .any(|prefix| lower.starts_with(&prefix.to_lowercase()))
    }

    fn is_sensitive_key_chord(&self, modifiers: &[String], key: &str, ctx: &ActionContext) -> bool {
        let lower_key = key.to_lowercase();
        let has_cmd = modifiers
            .iter()
            .any(|m| matches!(m.to_lowercase().as_str(), "cmd" | "command" | "super"));
        let is_delete_or_send = has_cmd
            && matches!(
                lower_key.as_str(),
                "backspace" | "delete" | "return" | "enter"
            );
        if !is_delete_or_send {
            return false;
        }
        ctx.active_window_title.as_ref().is_some_and(|title| {
            let lower_title = title.to_lowercase();
            self.policy
                .sensitive_title_keywords
                .iter()
                .any(|kw| lower_title.contains(&kw.to_lowercase()))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::action::ActionTarget;

    #[test]
    fn allows_benign_actions_and_reflexes() {
        let gate = SafetyGate::default();
        let ctx = ActionContext::default();
        assert_eq!(
            gate.evaluate(&DesktopAction::Stop, &ctx),
            SafetyDecision::Allow
        );
        assert_eq!(
            gate.evaluate(
                &DesktopAction::OpenApp {
                    name: "Safari".to_owned()
                },
                &ctx
            ),
            SafetyDecision::Allow
        );
        assert_eq!(
            gate.evaluate(
                &DesktopAction::Click {
                    target: ActionTarget::AxElementId(3),
                    double: false
                },
                &ctx
            ),
            SafetyDecision::Allow
        );
    }

    #[test]
    fn requires_confirmation_for_irreversible_actions() {
        let gate = SafetyGate::default();
        let ctx = ActionContext::default();

        assert!(matches!(
            gate.evaluate(
                &DesktopAction::DeleteItem {
                    description: "report.pdf".to_owned()
                },
                &ctx
            ),
            SafetyDecision::RequireConfirmation { .. }
        ));
        assert!(matches!(
            gate.evaluate(
                &DesktopAction::SendMessage {
                    recipient: "Alice".to_owned(),
                    preview: "hi".to_owned()
                },
                &ctx
            ),
            SafetyDecision::RequireConfirmation { .. }
        ));
        assert!(matches!(
            gate.evaluate(
                &DesktopAction::ApprovePayment {
                    description: "Order #42".to_owned()
                },
                &ctx
            ),
            SafetyDecision::RequireConfirmation { .. }
        ));
        assert!(matches!(
            gate.evaluate(
                &DesktopAction::RunShell {
                    command: "ls -la".to_owned()
                },
                &ctx
            ),
            SafetyDecision::RequireConfirmation { .. }
        ));
    }

    #[test]
    fn hard_blocks_secrets_password_managers_and_destructive_shell() {
        let gate = SafetyGate::default();

        let pw_ctx = ActionContext {
            target_is_password_field: true,
            ..Default::default()
        };
        assert!(matches!(
            gate.evaluate(
                &DesktopAction::TypeText {
                    text: "secret".to_owned(),
                    submit: true
                },
                &pw_ctx
            ),
            SafetyDecision::HardBlock { .. }
        ));

        let secure_ctx = ActionContext {
            target_is_secure_input: true,
            ..Default::default()
        };
        assert!(matches!(
            gate.evaluate(
                &DesktopAction::KeyChord {
                    modifiers: vec!["cmd".to_owned()],
                    key: "v".to_owned()
                },
                &secure_ctx
            ),
            SafetyDecision::HardBlock { .. }
        ));

        let manager_ctx = ActionContext {
            active_app_bundle_id: Some("com.1password.1password".to_owned()),
            ..Default::default()
        };
        assert!(matches!(
            gate.evaluate(
                &DesktopAction::Click {
                    target: ActionTarget::AxElementId(1),
                    double: false
                },
                &manager_ctx
            ),
            SafetyDecision::HardBlock { .. }
        ));

        let default_ctx = ActionContext::default();
        for cmd in [
            "rm -rf /tmp/foo",
            "sudo reboot",
            "mkfs.ext4 /dev/sda",
            "dd if=/dev/zero",
        ] {
            assert!(matches!(
                gate.evaluate(
                    &DesktopAction::RunShell {
                        command: cmd.to_owned()
                    },
                    &default_ctx
                ),
                SafetyDecision::HardBlock { .. }
            ));
        }
    }

    #[test]
    fn requires_confirmation_for_send_chord_in_sensitive_window() {
        let gate = SafetyGate::default();
        let ctx = ActionContext {
            active_window_title: Some("WeChat - Team Group".to_owned()),
            ..Default::default()
        };
        assert!(matches!(
            gate.evaluate(
                &DesktopAction::KeyChord {
                    modifiers: vec!["cmd".to_owned()],
                    key: "return".to_owned()
                },
                &ctx
            ),
            SafetyDecision::RequireConfirmation { .. }
        ));
    }
}
