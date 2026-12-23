use crate::action::{DesktopAction, ExecutionTier, ScrollDirection};

/// Result of a deterministic L0 reflex match.
#[derive(Debug, Clone, PartialEq)]
pub struct ReflexMatch {
    pub action: DesktopAction,
    pub tier: ExecutionTier,
    pub rule: &'static str,
}

/// Deterministic, zero-model bilingual (Chinese & English) command router for L0.
#[derive(Debug, Default)]
pub struct ReflexRouter;

impl ReflexRouter {
    pub fn new() -> Self {
        Self
    }

    /// Attempts to match a spoken or typed command directly to an atomic action.
    /// Returns `None` for open-ended requests that should proceed to L1/L2 planning.
    pub fn route(&self, raw_input: &str) -> Option<ReflexMatch> {
        let trimmed = raw_input
            .trim()
            .trim_end_matches(['。', '！', '!', '.', '，', ',']);
        if trimmed.is_empty() {
            return None;
        }

        let lower = trimmed.to_lowercase();

        // Stop / abort commands.
        if matches!(
            lower.as_str(),
            "停" | "停止" | "别动" | "停下" | "stop" | "halt" | "cancel"
        ) {
            return Some(ReflexMatch {
                action: DesktopAction::Stop,
                tier: ExecutionTier::L0Reflex,
                rule: "stop",
            });
        }

        // Undo commands.
        if matches!(lower.as_str(), "撤销" | "撤回" | "undo") {
            return Some(ReflexMatch {
                action: DesktopAction::Undo,
                tier: ExecutionTier::L0Reflex,
                rule: "undo",
            });
        }

        // Scroll commands.
        if matches!(lower.as_str(), "往下滚" | "向下滚动" | "scroll down") {
            return Some(ReflexMatch {
                action: DesktopAction::Scroll {
                    direction: ScrollDirection::Down,
                    amount: 5,
                },
                tier: ExecutionTier::L0Reflex,
                rule: "scroll_down",
            });
        }
        if matches!(lower.as_str(), "往上滚" | "向上滚动" | "scroll up") {
            return Some(ReflexMatch {
                action: DesktopAction::Scroll {
                    direction: ScrollDirection::Up,
                    amount: 5,
                },
                tier: ExecutionTier::L0Reflex,
                rule: "scroll_up",
            });
        }

        // Open / launch app commands (preserve original casing of the app name).
        if let Some(app_name) = strip_open_prefix(trimmed, &lower) {
            let app_name = app_name.trim();
            if !app_name.is_empty() {
                return Some(ReflexMatch {
                    action: DesktopAction::OpenApp {
                        name: app_name.to_owned(),
                    },
                    tier: ExecutionTier::L0Reflex,
                    rule: "open_app",
                });
            }
        }

        None
    }
}

fn strip_open_prefix<'a>(original: &'a str, lower: &str) -> Option<&'a str> {
    if let Some(rest) = original.strip_prefix("打开") {
        return Some(rest);
    }
    if lower.starts_with("open ") {
        return Some(&original[5..]);
    }
    if lower.starts_with("launch ") {
        return Some(&original[7..]);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn routes_bilingual_stop_commands() {
        let router = ReflexRouter::new();
        for cmd in [
            "停",
            "停止。",
            "别动!",
            "停下",
            "Stop",
            "  HALT  ",
            "cancel",
        ] {
            let matched = router.route(cmd).expect("expected stop match");
            assert_eq!(matched.action, DesktopAction::Stop);
            assert_eq!(matched.tier, ExecutionTier::L0Reflex);
        }
    }

    #[test]
    fn routes_undo_and_scroll_commands() {
        let router = ReflexRouter::new();
        assert_eq!(router.route("撤销").unwrap().action, DesktopAction::Undo);
        assert_eq!(router.route("UNDO").unwrap().action, DesktopAction::Undo);
        assert_eq!(
            router.route("往下滚").unwrap().action,
            DesktopAction::Scroll {
                direction: ScrollDirection::Down,
                amount: 5
            }
        );
        assert_eq!(
            router.route("Scroll Up.").unwrap().action,
            DesktopAction::Scroll {
                direction: ScrollDirection::Up,
                amount: 5
            }
        );
    }

    #[test]
    fn routes_open_app_preserving_case() {
        let router = ReflexRouter::new();
        assert_eq!(
            router.route("打开 Safari").unwrap().action,
            DesktopAction::OpenApp {
                name: "Safari".to_owned()
            }
        );
        assert_eq!(
            router.route("  open Visual Studio Code ").unwrap().action,
            DesktopAction::OpenApp {
                name: "Visual Studio Code".to_owned()
            }
        );
        assert_eq!(
            router.route("Launch Finder").unwrap().action,
            DesktopAction::OpenApp {
                name: "Finder".to_owned()
            }
        );
    }

    #[test]
    fn returns_none_for_complex_requests_or_empty_prefix() {
        let router = ReflexRouter::new();
        assert!(router.route("帮我整理这份财报").is_none());
        assert!(router.route("打开   ").is_none());
        assert!(router.route("open ").is_none());
        assert!(router.route("   ").is_none());
    }
}
