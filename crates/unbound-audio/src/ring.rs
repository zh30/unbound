use rtrb::{Consumer, Producer, RingBuffer};

/// Creates a lock-free single-producer / single-consumer PCM ring buffer pair.
pub fn pcm_ring_buffer(capacity_samples: usize) -> (PcmRingWriter, PcmRingReader) {
    let (producer, consumer) = RingBuffer::new(capacity_samples);
    (PcmRingWriter { producer }, PcmRingReader { consumer })
}

/// Real-time safe PCM ring buffer producer (zero heap allocations on write).
pub struct PcmRingWriter {
    producer: Producer<f32>,
}

impl PcmRingWriter {
    /// Pushes as many samples as currently fit, dropping excess samples without panicking.
    /// Returns the number of samples written.
    pub fn push_slice(&mut self, samples: &[f32]) -> usize {
        let writable = self.producer.slots().min(samples.len());
        if writable == 0 {
            return 0;
        }
        if let Ok(mut chunk) = self.producer.write_chunk(writable) {
            let (first, second) = chunk.as_mut_slices();
            let first_len = first.len();
            first.copy_from_slice(&samples[..first_len]);
            if !second.is_empty() {
                second.copy_from_slice(&samples[first_len..writable]);
            }
            chunk.commit_all();
            writable
        } else {
            0
        }
    }

    pub fn free_slots(&self) -> usize {
        self.producer.slots()
    }
}

/// Real-time safe PCM ring buffer consumer with O(1) barge-in flush.
pub struct PcmRingReader {
    consumer: Consumer<f32>,
}

impl PcmRingReader {
    /// Pops up to `out.len()` samples into `out`. Returns the number of samples read.
    pub fn pop_slice(&mut self, out: &mut [f32]) -> usize {
        let readable = self.consumer.slots().min(out.len());
        if readable == 0 {
            return 0;
        }
        if let Ok(chunk) = self.consumer.read_chunk(readable) {
            let (first, second) = chunk.as_slices();
            let first_len = first.len();
            out[..first_len].copy_from_slice(first);
            if !second.is_empty() {
                out[first_len..readable].copy_from_slice(second);
            }
            chunk.commit_all();
            readable
        } else {
            0
        }
    }

    /// Immediately drains all queued playback samples on barge-in.
    /// Returns the number of discarded samples.
    pub fn drain_all(&mut self) -> usize {
        let readable = self.consumer.slots();
        if readable == 0 {
            return 0;
        }
        if let Ok(chunk) = self.consumer.read_chunk(readable) {
            chunk.commit_all();
            readable
        } else {
            0
        }
    }

    pub fn available_samples(&self) -> usize {
        self.consumer.slots()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn push_pop_preserves_order_and_drops_overflow_safely() {
        let (mut writer, mut reader) = pcm_ring_buffer(4);
        let written = writer.push_slice(&[1.0, 2.0, 3.0, 4.0, 5.0, 6.0]);
        assert_eq!(written, 4);
        assert_eq!(reader.available_samples(), 4);

        let mut out = [0.0f32; 4];
        let read = reader.pop_slice(&mut out);
        assert_eq!(read, 4);
        assert_eq!(out, [1.0, 2.0, 3.0, 4.0]);
        assert_eq!(reader.available_samples(), 0);
    }

    #[test]
    fn wraps_around_and_drains_all_on_barge_in() {
        let (mut writer, mut reader) = pcm_ring_buffer(6);
        assert_eq!(writer.push_slice(&[1.0, 2.0, 3.0, 4.0]), 4);

        let mut tmp = [0.0f32; 3];
        assert_eq!(reader.pop_slice(&mut tmp), 3);
        assert_eq!(tmp, [1.0, 2.0, 3.0]);

        // Wraps across ring boundary.
        assert_eq!(writer.push_slice(&[5.0, 6.0, 7.0, 8.0]), 4);
        assert_eq!(reader.available_samples(), 5);

        let drained = reader.drain_all();
        assert_eq!(drained, 5);
        assert_eq!(reader.available_samples(), 0);
    }
}
