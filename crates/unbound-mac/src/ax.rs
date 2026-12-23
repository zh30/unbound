use serde::{Deserialize, Serialize};
use thiserror::Error;
use unbound_core::ScreenPoint;

#[derive(Debug, Error)]
pub enum AxError {
    #[error("accessibility permission denied")]
    PermissionDenied,
    #[error("element #{0} not found in snapshot")]
    ElementNotFound(u32),
    #[error("native accessibility error: {0}")]
    Platform(String),
}

/// Logical frame of an Accessibility element.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AxRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl AxRect {
    pub fn center(&self) -> ScreenPoint {
        ScreenPoint {
            x: self.x + self.width / 2.0,
            y: self.y + self.height / 2.0,
        }
    }
}

/// Normalized macOS Accessibility element role.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum AxRole {
    Window,
    Button,
    TextField,
    SecureTextField,
    MenuItem,
    Link,
    Checkbox,
    ListItem,
    StaticText,
    Group,
    Other(String),
}

impl AxRole {
    pub fn label(&self) -> &str {
        match self {
            AxRole::Window => "Window",
            AxRole::Button => "Button",
            AxRole::TextField => "TextField",
            AxRole::SecureTextField => "SecureTextField",
            AxRole::MenuItem => "MenuItem",
            AxRole::Link => "Link",
            AxRole::Checkbox => "Checkbox",
            AxRole::ListItem => "ListItem",
            AxRole::StaticText => "StaticText",
            AxRole::Group => "Group",
            AxRole::Other(s) => s.as_str(),
        }
    }

    pub fn is_interactive(&self) -> bool {
        matches!(
            self,
            AxRole::Button
                | AxRole::TextField
                | AxRole::SecureTextField
                | AxRole::MenuItem
                | AxRole::Link
                | AxRole::Checkbox
                | AxRole::ListItem
        )
    }
}

/// Single element in an Accessibility snapshot with a compact short ID.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AxElement {
    pub id: u32,
    pub role: AxRole,
    pub title: Option<String>,
    pub value: Option<String>,
    pub frame: AxRect,
    pub enabled: bool,
    pub focused: bool,
}

/// Snapshot of the frontmost window's Accessibility tree.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AxTreeSnapshot {
    pub app_name: String,
    pub bundle_id: String,
    pub window_title: String,
    pub elements: Vec<AxElement>,
}

impl AxTreeSnapshot {
    /// Formats interactive (or titled) elements as compact prompt lines while skipping
    /// empty structural groups and redacting `SecureTextField` values.
    pub fn to_compact_prompt_lines(&self) -> String {
        let mut lines = Vec::new();
        for el in &self.elements {
            let has_title = el.title.as_deref().is_some_and(|t| !t.trim().is_empty());
            let has_value = el.value.as_deref().is_some_and(|v| !v.trim().is_empty());

            // Skip empty non-interactive grouping containers to keep prefill lean.
            if matches!(el.role, AxRole::Group) && !has_title && !has_value {
                continue;
            }
            if !el.role.is_interactive() && !has_title && !has_value {
                continue;
            }

            let center = el.frame.center();
            let title = el.title.as_deref().unwrap_or("");
            let value_part = match (&el.role, el.value.as_deref()) {
                (AxRole::SecureTextField, Some(_)) => " val=\"[REDACTED]\"".to_owned(),
                (_, Some(v)) if !v.is_empty() => format!(" val=\"{v}\""),
                _ => String::new(),
            };
            let focused = if el.focused { " *focused" } else { "" };
            let disabled = if !el.enabled { " *disabled" } else { "" };

            lines.push(format!(
                "#{} [{}] \"{}\"{} @({:.0},{:.0}){}{}",
                el.id,
                el.role.label(),
                title,
                value_part,
                center.x,
                center.y,
                focused,
                disabled
            ));
        }
        lines.join("\n")
    }
}

/// Platform abstraction for reading and actuating macOS `AXUIElement` trees.
pub trait AccessibilityProvider: Send + Sync {
    fn snapshot_frontmost(&self) -> Result<AxTreeSnapshot, AxError>;
    fn press_element(&self, element_id: u32) -> Result<(), AxError>;
    fn set_value(&self, element_id: u32, value: &str) -> Result<(), AxError>;
}

/// In-memory mock provider for cross-platform unit testing.
#[derive(Debug, Default)]
pub struct MockAccessibilityProvider {
    snapshot: Option<AxTreeSnapshot>,
}

impl MockAccessibilityProvider {
    pub fn with_snapshot(snapshot: AxTreeSnapshot) -> Self {
        Self {
            snapshot: Some(snapshot),
        }
    }
}

impl AccessibilityProvider for MockAccessibilityProvider {
    fn snapshot_frontmost(&self) -> Result<AxTreeSnapshot, AxError> {
        self.snapshot
            .clone()
            .ok_or_else(|| AxError::Platform("no mock snapshot configured".to_owned()))
    }

    fn press_element(&self, element_id: u32) -> Result<(), AxError> {
        let snap = self.snapshot_frontmost()?;
        snap.elements
            .iter()
            .find(|e| e.id == element_id)
            .map(|_| ())
            .ok_or(AxError::ElementNotFound(element_id))
    }

    fn set_value(&self, element_id: u32, _value: &str) -> Result<(), AxError> {
        self.press_element(element_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compacts_tree_skips_empty_groups_and_redacts_passwords() {
        let snapshot = AxTreeSnapshot {
            app_name: "Safari".to_owned(),
            bundle_id: "com.apple.Safari".to_owned(),
            window_title: "Sign In".to_owned(),
            elements: vec![
                AxElement {
                    id: 1,
                    role: AxRole::Group,
                    title: None,
                    value: None,
                    frame: AxRect {
                        x: 0.0,
                        y: 0.0,
                        width: 800.0,
                        height: 600.0,
                    },
                    enabled: true,
                    focused: false,
                },
                AxElement {
                    id: 2,
                    role: AxRole::Button,
                    title: Some("Submit".to_owned()),
                    value: None,
                    frame: AxRect {
                        x: 100.0,
                        y: 200.0,
                        width: 80.0,
                        height: 40.0,
                    },
                    enabled: true,
                    focused: false,
                },
                AxElement {
                    id: 3,
                    role: AxRole::SecureTextField,
                    title: Some("Password".to_owned()),
                    value: Some("super-secret-123".to_owned()),
                    frame: AxRect {
                        x: 100.0,
                        y: 120.0,
                        width: 200.0,
                        height: 30.0,
                    },
                    enabled: true,
                    focused: true,
                },
            ],
        };

        let compact = snapshot.to_compact_prompt_lines();
        assert!(!compact.contains("#1 [Group]"));
        assert!(compact.contains("#2 [Button] \"Submit\" @(140,220)"));
        assert!(
            compact.contains(
                "#3 [SecureTextField] \"Password\" val=\"[REDACTED]\" @(200,135) *focused"
            )
        );
        assert!(!compact.contains("super-secret-123"));
    }

    #[test]
    fn mock_provider_checks_element_existence() {
        let provider = MockAccessibilityProvider::with_snapshot(AxTreeSnapshot {
            app_name: "Finder".to_owned(),
            bundle_id: "com.apple.finder".to_owned(),
            window_title: "Desktop".to_owned(),
            elements: vec![AxElement {
                id: 7,
                role: AxRole::Button,
                title: Some("Open".to_owned()),
                value: None,
                frame: AxRect {
                    x: 0.0,
                    y: 0.0,
                    width: 20.0,
                    height: 20.0,
                },
                enabled: true,
                focused: false,
            }],
        });

        assert!(provider.press_element(7).is_ok());
        assert!(matches!(
            provider.press_element(99),
            Err(AxError::ElementNotFound(99))
        ));
    }
}
