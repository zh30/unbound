use serde::{Deserialize, Serialize};
use unbound_core::SessionState;

/// Per-stage latency telemetry surfaced in Unbound's native profiler panel.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LatencyTelemetry {
    pub l0_reflex_us: Option<u64>,
    pub ax_tree_ms: Option<u32>,
    pub screen_diff_ms: Option<u32>,
    pub system1_ttfa_ms: Option<u32>,
    pub system2_step_ms: Option<u32>,
}

/// Immutable state snapshot rendered by the native GPUI floating orb / HUD.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UiSnapshot {
    pub state: SessionState,
    pub mic_level_rms: f32,
    pub tts_level_rms: f32,
    pub pending_approval: Option<String>,
    pub last_transcript: String,
    pub telemetry: LatencyTelemetry,
}

impl Default for UiSnapshot {
    fn default() -> Self {
        Self {
            state: SessionState::Idle,
            mic_level_rms: 0.0,
            tts_level_rms: 0.0,
            pending_approval: None,
            last_transcript: String::new(),
            telemetry: LatencyTelemetry::default(),
        }
    }
}
