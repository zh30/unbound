//! Core domain types, deterministic L0 reflex routing, safety policy enforcement,
//! session state machine, and dual-track GPU scheduling for Unbound.

pub mod action;
pub mod reflex;
pub mod safety;
pub mod scheduler;
pub mod session;

pub use action::{
    ActionContext, ActionOrigin, ActionTarget, DesktopAction, ExecutionTier, ScreenPoint,
    ScrollDirection,
};
pub use reflex::{ReflexMatch, ReflexRouter};
pub use safety::{SafetyDecision, SafetyGate, SafetyPolicy};
pub use scheduler::{DualTrackScheduler, GpuTask, ScheduledSlice, WorkloadPriority};
pub use session::{SessionController, SessionEvent, SessionState};
