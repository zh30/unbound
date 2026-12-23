//! macOS native perception, accessibility tree compression, dirty-region frame diffing,
//! human-first input preemption, and click-through overlay contracts.

pub mod ax;
pub mod capture;
pub mod input;
pub mod overlay;

pub use ax::{
    AccessibilityProvider, AxElement, AxError, AxRect, AxRole, AxTreeSnapshot,
    MockAccessibilityProvider,
};
pub use capture::{CaptureError, DirtyRegion, FrameDiffer, PixelRect, ScreenCapture};
pub use input::{
    HumanPreemptDetector, InputError, InputInjector, PhysicalInputEvent, PreemptReason,
    UNBOUND_EVENT_SOURCE_TAG,
};
pub use overlay::{OverlayAnnotation, OverlayError, OverlayRenderer};
