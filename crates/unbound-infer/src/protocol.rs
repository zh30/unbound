use bytes::{Buf, BufMut, BytesMut};
use serde::{Deserialize, Serialize};
use thiserror::Error;
use unbound_core::DesktopAction;

/// Hard upper bound for a single UDS control message (16 MiB).
pub const MAX_FRAME_BYTES: usize = 16 * 1024 * 1024;

#[derive(Debug, Error)]
pub enum ProtocolError {
    #[error("frame payload {actual} bytes exceeds maximum {max} bytes")]
    FrameTooLarge { actual: usize, max: usize },
    #[error("JSON serialization error: {0}")]
    Json(#[from] serde_json::Error),
}

/// Zero-copy POSIX shared-memory slot metadata passed over the UDS control socket.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShmSlotDescriptor {
    pub shm_name: String,
    pub offset_bytes: u64,
    pub len_bytes: u32,
    pub width: u32,
    pub height: u32,
    pub generation: u64,
}

/// Control messages exchanged between the Rust host and local inference workers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ControlMessage {
    Ping,
    Pong,
    AudioChunkReady(ShmSlotDescriptor),
    ScreenRoiReady(ShmSlotDescriptor),
    AxSnapshot {
        compact_tree: String,
    },
    BargeIn {
        generation: u64,
    },
    ActionProposal {
        action: DesktopAction,
        confidence: f32,
    },
    Error {
        code: String,
        message: String,
    },
}

/// Encodes a `ControlMessage` as a 4-byte big-endian length prefix followed by UTF-8 JSON.
pub fn encode_frame(msg: &ControlMessage, dst: &mut BytesMut) -> Result<(), ProtocolError> {
    let payload = serde_json::to_vec(msg)?;
    if payload.len() > MAX_FRAME_BYTES {
        return Err(ProtocolError::FrameTooLarge {
            actual: payload.len(),
            max: MAX_FRAME_BYTES,
        });
    }
    dst.reserve(4 + payload.len());
    dst.put_u32(payload.len() as u32);
    dst.extend_from_slice(&payload);
    Ok(())
}

/// Attempts to decode one length-prefixed `ControlMessage` from `src`.
/// Returns `Ok(None)` if the buffer does not yet contain a complete frame.
pub fn decode_frame(src: &mut BytesMut) -> Result<Option<ControlMessage>, ProtocolError> {
    if src.len() < 4 {
        return Ok(None);
    }
    let len = u32::from_be_bytes([src[0], src[1], src[2], src[3]]) as usize;
    if len > MAX_FRAME_BYTES {
        return Err(ProtocolError::FrameTooLarge {
            actual: len,
            max: MAX_FRAME_BYTES,
        });
    }
    if src.len() < 4 + len {
        return Ok(None);
    }
    src.advance(4);
    let payload = src.split_to(len);
    let msg = serde_json::from_slice(&payload)?;
    Ok(Some(msg))
}

#[cfg(test)]
mod tests {
    use super::*;
    use unbound_core::{ActionTarget, ScreenPoint};

    #[test]
    fn round_trips_control_messages_and_handles_partial_buffers() {
        let msg = ControlMessage::ActionProposal {
            action: DesktopAction::Click {
                target: ActionTarget::Coordinates(ScreenPoint { x: 420.0, y: 180.0 }),
                double: false,
            },
            confidence: 0.96,
        };

        let mut buf = BytesMut::new();
        encode_frame(&msg, &mut buf).unwrap();

        // Feed only the first 6 bytes to simulate fragmented socket read.
        let mut partial = buf.split_to(6);
        assert!(decode_frame(&mut partial).unwrap().is_none());

        partial.extend_from_slice(&buf);
        let decoded = decode_frame(&mut partial).unwrap().unwrap();
        assert_eq!(decoded, msg);
        assert!(partial.is_empty());
    }

    #[test]
    fn rejects_oversized_frame_length_prefix() {
        let mut buf = BytesMut::new();
        buf.put_u32((MAX_FRAME_BYTES + 1) as u32);
        let err = decode_frame(&mut buf).unwrap_err();
        assert!(matches!(err, ProtocolError::FrameTooLarge { .. }));
    }
}
