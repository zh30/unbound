//! Lock-free real-time PCM buffering, atomic barge-in generation tracking, and
//! full-duplex macOS `VoiceProcessingIO` audio contracts.

pub mod duplex;
#[cfg(target_os = "macos")]
pub mod macos_vpio;
pub mod ring;

pub use duplex::{AudioChunk, AudioError, AudioFormat, BargeInController, FullDuplexAudio};
pub use ring::{PcmRingReader, PcmRingWriter, pcm_ring_buffer};
