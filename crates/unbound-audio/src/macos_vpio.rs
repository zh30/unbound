//! macOS `kAudioUnitSubType_VoiceProcessingIO` scaffold (M3 target).
//!
//! Real-time render callback contract for M2 Max hardware bring-up:
//! 1. Enable hardware AEC (`kAUVoiceIOProperty_BypassVoiceProcessing = 0`).
//! 2. Enable automatic gain control (`kAUVoiceIOProperty_VoiceProcessingEnableAGC = 1`).
//! 3. Configure canonical Float32 non-interleaved PCM at `16 kHz` or `24 kHz`.
//! 4. Render/capture callbacks must NEVER allocate, lock mutexes, or log; interact
//!    exclusively with `PcmRingWriter`, `PcmRingReader`, and `BargeInController`.

use crate::duplex::AudioFormat;

/// Configuration parameters for initializing CoreAudio `VoiceProcessingIO`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VpioConfig {
    pub format: AudioFormat,
    pub enable_aec: bool,
    pub enable_agc: bool,
}

impl Default for VpioConfig {
    fn default() -> Self {
        Self {
            format: AudioFormat::duplex_24k_80ms(),
            enable_aec: true,
            enable_agc: true,
        }
    }
}
