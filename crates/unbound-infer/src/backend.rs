use serde::{Deserialize, Serialize};
use thiserror::Error;
use unbound_core::DesktopAction;

use crate::protocol::ShmSlotDescriptor;

#[derive(Debug, Error)]
pub enum BackendError {
    #[error("worker unavailable: {0}")]
    Unavailable(String),
    #[error("IPC protocol error: {0}")]
    Protocol(String),
    #[error("inference cancelled")]
    Cancelled,
}

/// Liveness and latency snapshot reported by a local inference worker.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackendHealth {
    pub alive: bool,
    pub ttft_ms: Option<u32>,
    pub active_model: String,
}

/// System 1 backend contract (e.g., `llama.cpp-omni` Metal serving `MiniCPM-o 4.5`).
pub trait DuplexOmniBackend: Send + Sync {
    fn health(&self) -> Result<BackendHealth, BackendError>;
    fn submit_audio_slot(&self, slot: ShmSlotDescriptor) -> Result<(), BackendError>;
    fn submit_screen_roi_slot(&self, slot: ShmSlotDescriptor) -> Result<(), BackendError>;
    fn send_barge_in(&self, generation: u64) -> Result<(), BackendError>;
}

/// System 2 backend contract (e.g., Apple MLX native backend or custom Rust+Metal engine).
pub trait PlannerVlmBackend: Send + Sync {
    fn health(&self) -> Result<BackendHealth, BackendError>;
    fn propose_action(
        &self,
        goal: &str,
        compact_ax_tree: &str,
        roi_slot: Option<ShmSlotDescriptor>,
    ) -> Result<Option<DesktopAction>, BackendError>;
}
