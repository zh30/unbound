use serde::{Deserialize, Serialize};

/// Origin of an input or control action.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ActionOrigin {
    Human,
    Agent,
}

/// Logical screen point in display coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ScreenPoint {
    pub x: f64,
    pub y: f64,
}

/// Scroll direction for desktop navigation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ScrollDirection {
    Up,
    Down,
    Left,
    Right,
}

/// Target locator for a desktop action.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ActionTarget {
    /// Accessibility tree short element ID assigned during snapshot compression.
    AxElementId(u32),
    /// Direct logical display coordinates (fallback from visual grounder).
    Coordinates(ScreenPoint),
    /// Target application name.
    AppName(String),
}

/// Execution ladder tier indicating how an action was resolved.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExecutionTier {
    /// Sub-millisecond deterministic local rule match without any model call.
    L0Reflex,
    /// Native macOS Accessibility Tree inspection and direct AX action.
    L1Accessibility,
    /// Continuous ScreenCaptureKit ROI frame diff plus local VLM visual grounding.
    L2VisionGrounder,
}

/// Desktop actions emitted by L0 reflex routing or System 1 / System 2 inference.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum DesktopAction {
    Stop,
    Undo,
    Click {
        target: ActionTarget,
        double: bool,
    },
    TypeText {
        text: String,
        submit: bool,
    },
    KeyChord {
        modifiers: Vec<String>,
        key: String,
    },
    Scroll {
        direction: ScrollDirection,
        amount: i32,
    },
    OpenApp {
        name: String,
    },
    FocusApp {
        name: String,
    },
    DeleteItem {
        description: String,
    },
    SendMessage {
        recipient: String,
        preview: String,
    },
    RunShell {
        command: String,
    },
    ApprovePayment {
        description: String,
    },
}

/// Active desktop security context attached when evaluating a `DesktopAction`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActionContext {
    pub active_app_bundle_id: Option<String>,
    pub active_window_title: Option<String>,
    pub target_is_password_field: bool,
    pub target_is_secure_input: bool,
}
