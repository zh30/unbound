use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum AudioError {
    #[error("microphone permission denied")]
    PermissionDenied,
    #[error("audio device unavailable: {0}")]
    DeviceUnavailable(String),
    #[error("CoreAudio VoiceProcessingIO error: {0}")]
    Platform(String),
}

/// PCM stream format used across capture, IPC shared memory, and playback.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AudioFormat {
    pub sample_rate_hz: u32,
    pub channels: u16,
    pub frame_duration_ms: u16,
}

impl AudioFormat {
    /// 16 kHz mono, 20 ms frames (320 samples/frame) for low-latency ASR/AEC capture.
    pub const fn duplex_16k_20ms() -> Self {
        Self {
            sample_rate_hz: 16_000,
            channels: 1,
            frame_duration_ms: 20,
        }
    }

    /// 24 kHz mono, 80 ms frames (1920 samples/frame) for native omni full-duplex streaming.
    pub const fn duplex_24k_80ms() -> Self {
        Self {
            sample_rate_hz: 24_000,
            channels: 1,
            frame_duration_ms: 80,
        }
    }

    pub const fn samples_per_frame(&self) -> usize {
        (self.sample_rate_hz as usize * self.frame_duration_ms as usize / 1000)
            * self.channels as usize
    }
}

/// Timestamped PCM chunk tagged with its barge-in `generation`.
#[derive(Debug, Clone, PartialEq)]
pub struct AudioChunk {
    pub generation: u64,
    pub timestamp_ms: u64,
    pub samples: Vec<f32>,
}

/// Lock-free generation counter allowing O(1) barge-in cancellation on real-time audio threads.
#[derive(Debug, Default)]
pub struct BargeInController {
    generation: AtomicU64,
}

impl BargeInController {
    pub fn new() -> Self {
        Self {
            generation: AtomicU64::new(0),
        }
    }

    pub fn current_generation(&self) -> u64 {
        self.generation.load(Ordering::Acquire)
    }

    /// Bumps the generation atomically so stale queued playback frames are dropped immediately.
    pub fn trigger_barge_in(&self) -> u64 {
        self.generation.fetch_add(1, Ordering::AcqRel) + 1
    }

    pub fn is_fresh(&self, chunk_generation: u64) -> bool {
        chunk_generation == self.current_generation()
    }
}

/// Platform contract for full-duplex hardware-AEC audio I/O.
pub trait FullDuplexAudio: Send + Sync {
    fn start(&mut self) -> Result<(), AudioError>;
    fn stop(&mut self) -> Result<(), AudioError>;
    fn hardware_aec_enabled(&self) -> bool;
    fn format(&self) -> AudioFormat;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_compute_exact_frame_sizes() {
        assert_eq!(AudioFormat::duplex_16k_20ms().samples_per_frame(), 320);
        assert_eq!(AudioFormat::duplex_24k_80ms().samples_per_frame(), 1920);
    }

    #[test]
    fn barge_in_invalidates_previous_generation() {
        let controller = BargeInController::new();
        assert_eq!(controller.current_generation(), 0);
        assert!(controller.is_fresh(0));

        let next = controller.trigger_barge_in();
        assert_eq!(next, 1);
        assert!(!controller.is_fresh(0));
        assert!(controller.is_fresh(1));
    }
}
