use serde::{Deserialize, Serialize};
use thiserror::Error;
use unbound_core::ScreenPoint;

use crate::ax::AxRect;

#[derive(Debug, Error)]
pub enum OverlayError {
    #[error("overlay renderer error: {0}")]
    Platform(String),
}

/// Visual annotations rendered on a click-through borderless `NSPanel` excluded
/// from `ScreenCaptureKit` capture via `SCContentFilter`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum OverlayAnnotation {
    HighlightBox {
        rect: AxRect,
        label: Option<String>,
        color_hex: String,
    },
    Pointer {
        point: ScreenPoint,
        label: Option<String>,
    },
    Banner {
        text: String,
    },
    ApprovalPrompt {
        action_summary: String,
        risk_reason: String,
    },
}

/// Contract implemented by the native macOS `NSPanel` overlay renderer.
pub trait OverlayRenderer: Send + Sync {
    fn show(&mut self, annotations: &[OverlayAnnotation]) -> Result<(), OverlayError>;
    fn clear(&mut self) -> Result<(), OverlayError>;
}
