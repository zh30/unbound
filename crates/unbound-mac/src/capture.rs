use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum CaptureError {
    #[error("screen recording permission denied")]
    PermissionDenied,
    #[error("frame buffer size mismatch: expected {expected} bytes, got {actual}")]
    BufferSizeMismatch { expected: usize, actual: usize },
    #[error("frame dimension mismatch: ({w1}x{h1}) vs ({w2}x{h2})")]
    DimensionMismatch { w1: u32, h1: u32, w2: u32, h2: u32 },
    #[error("native screen capture error: {0}")]
    Platform(String),
}

/// Axis-aligned rectangle in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PixelRect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

/// Dirty region produced by `FrameDiffer` for cropped VLM visual prefill.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct DirtyRegion {
    pub bounds: PixelRect,
    pub changed_ratio: f32,
}

/// Tile-based RGBA8 frame differ returning the padded bounding box of changed tiles.
#[derive(Debug, Clone)]
pub struct FrameDiffer {
    pub tile_size: u32,
    pub channel_threshold: u8,
    pub padding_px: u32,
}

impl Default for FrameDiffer {
    fn default() -> Self {
        Self {
            tile_size: 16,
            channel_threshold: 12,
            padding_px: 16,
        }
    }
}

impl FrameDiffer {
    pub fn new(tile_size: u32, channel_threshold: u8, padding_px: u32) -> Self {
        assert!(tile_size > 0, "tile_size must be > 0");
        Self {
            tile_size,
            channel_threshold,
            padding_px,
        }
    }

    /// Compares two RGBA8 frames of equal dimensions and returns the expanded dirty ROI,
    /// or `None` when no tile differs beyond `channel_threshold`.
    #[allow(clippy::too_many_arguments)]
    pub fn diff_rgba(
        &self,
        prev: &[u8],
        curr: &[u8],
        width: u32,
        height: u32,
    ) -> Result<Option<DirtyRegion>, CaptureError> {
        let expected = (width as usize) * (height as usize) * 4;
        if prev.len() != expected {
            return Err(CaptureError::BufferSizeMismatch {
                expected,
                actual: prev.len(),
            });
        }
        if curr.len() != expected {
            return Err(CaptureError::BufferSizeMismatch {
                expected,
                actual: curr.len(),
            });
        }
        if width == 0 || height == 0 {
            return Ok(None);
        }

        let tiles_x = width.div_ceil(self.tile_size);
        let tiles_y = height.div_ceil(self.tile_size);
        let total_tiles = (tiles_x as usize) * (tiles_y as usize);

        let mut min_tx = tiles_x;
        let mut min_ty = tiles_y;
        let mut max_tx = 0u32;
        let mut max_ty = 0u32;
        let mut changed_tiles = 0usize;

        for ty in 0..tiles_y {
            let y_start = ty * self.tile_size;
            let y_end = (y_start + self.tile_size).min(height);
            for tx in 0..tiles_x {
                let x_start = tx * self.tile_size;
                let x_end = (x_start + self.tile_size).min(width);

                if self.tile_changed(prev, curr, width, x_start, x_end, y_start, y_end) {
                    changed_tiles += 1;
                    min_tx = min_tx.min(tx);
                    min_ty = min_ty.min(ty);
                    max_tx = max_tx.max(tx);
                    max_ty = max_ty.max(ty);
                }
            }
        }

        if changed_tiles == 0 {
            return Ok(None);
        }

        let raw_x0 = min_tx * self.tile_size;
        let raw_y0 = min_ty * self.tile_size;
        let raw_x1 = ((max_tx + 1) * self.tile_size).min(width);
        let raw_y1 = ((max_ty + 1) * self.tile_size).min(height);

        let x0 = raw_x0.saturating_sub(self.padding_px);
        let y0 = raw_y0.saturating_sub(self.padding_px);
        let x1 = raw_x1.saturating_add(self.padding_px).min(width);
        let y1 = raw_y1.saturating_add(self.padding_px).min(height);

        Ok(Some(DirtyRegion {
            bounds: PixelRect {
                x: x0,
                y: y0,
                width: x1 - x0,
                height: y1 - y0,
            },
            changed_ratio: changed_tiles as f32 / total_tiles as f32,
        }))
    }

    #[allow(clippy::too_many_arguments)]
    fn tile_changed(
        &self,
        prev: &[u8],
        curr: &[u8],
        width: u32,
        x_start: u32,
        x_end: u32,
        y_start: u32,
        y_end: u32,
    ) -> bool {
        let thresh = self.channel_threshold;
        for y in y_start..y_end {
            let row_base = (y as usize) * (width as usize) * 4;
            for x in x_start..x_end {
                let idx = row_base + (x as usize) * 4;
                let dr = prev[idx].abs_diff(curr[idx]);
                let dg = prev[idx + 1].abs_diff(curr[idx + 1]);
                let db = prev[idx + 2].abs_diff(curr[idx + 2]);
                let da = prev[idx + 3].abs_diff(curr[idx + 3]);
                if dr > thresh || dg > thresh || db > thresh || da > thresh {
                    return true;
                }
            }
        }
        false
    }
}

/// Platform abstraction for continuous `ScreenCaptureKit` frame capture.
pub trait ScreenCapture: Send + Sync {
    fn start(&mut self) -> Result<(), CaptureError>;
    fn stop(&mut self) -> Result<(), CaptureError>;
    fn latest_frame_rgba(&self) -> Result<(u32, u32, Vec<u8>), CaptureError>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identical_frames_return_none() {
        let differ = FrameDiffer::default();
        let frame = vec![100u8; 64 * 64 * 4];
        let result = differ.diff_rgba(&frame, &frame, 64, 64).unwrap();
        assert!(result.is_none());
    }

    #[test]
    fn localized_change_returns_padded_clamped_roi() {
        let differ = FrameDiffer::new(16, 10, 8);
        let width = 64u32;
        let height = 64u32;
        let prev = vec![0u8; (width * height * 4) as usize];
        let mut curr = prev.clone();

        // Modify one pixel inside tile (1, 1) -> [16..32, 16..32].
        let idx = ((20 * width + 22) * 4) as usize;
        curr[idx] = 255;

        let roi = differ
            .diff_rgba(&prev, &curr, width, height)
            .unwrap()
            .unwrap();
        assert_eq!(
            roi.bounds,
            PixelRect {
                x: 8,
                y: 8,
                width: 32,
                height: 32,
            }
        );
        assert!((roi.changed_ratio - (1.0 / 16.0)).abs() < 1e-5);
    }

    #[test]
    fn rejects_mismatched_buffer_size() {
        let differ = FrameDiffer::default();
        let prev = vec![0u8; 16];
        let curr = vec![0u8; 8];
        let err = differ.diff_rgba(&prev, &curr, 2, 2).unwrap_err();
        assert!(matches!(err, CaptureError::BufferSizeMismatch { .. }));
    }
}
