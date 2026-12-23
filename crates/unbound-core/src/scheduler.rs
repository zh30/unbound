use std::cmp::Ordering;
use std::collections::BinaryHeap;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Scheduling lane protecting Apple Silicon's single GPU from voice frame drops.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum WorkloadPriority {
    BackgroundMaintenance = 0,
    System2ChunkedPrefill = 1,
    System1DuplexAudio = 2,
}

/// GPU workload submitted to `DualTrackScheduler`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GpuTask {
    pub id: Uuid,
    pub priority: WorkloadPriority,
    pub estimated_ms: u32,
    pub label: String,
}

impl GpuTask {
    pub fn new(priority: WorkloadPriority, estimated_ms: u32, label: impl Into<String>) -> Self {
        Self {
            id: Uuid::new_v4(),
            priority,
            estimated_ms,
            label: label.into(),
        }
    }
}

/// Unit of work popped from the scheduler after chunked prefill slicing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScheduledSlice {
    pub task_id: Uuid,
    pub priority: WorkloadPriority,
    pub slice_index: u32,
    pub slice_count: u32,
    pub slice_ms: u32,
    pub label: String,
}

struct QueueEntry {
    seq: u64,
    priority: WorkloadPriority,
    slice: ScheduledSlice,
}

impl PartialEq for QueueEntry {
    fn eq(&self, other: &Self) -> bool {
        self.priority == other.priority && self.seq == other.seq
    }
}

impl Eq for QueueEntry {}

impl PartialOrd for QueueEntry {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for QueueEntry {
    fn cmp(&self, other: &Self) -> Ordering {
        self.priority
            .cmp(&other.priority)
            // FIFO within the same priority lane.
            .then_with(|| other.seq.cmp(&self.seq))
    }
}

/// Priority scheduler ensuring System 1 duplex audio frames always preempt System 2
/// vision/planning prefills, slicing large prefills into bounded time quanta.
pub struct DualTrackScheduler {
    max_prefill_slice_ms: u32,
    next_seq: u64,
    queue: BinaryHeap<QueueEntry>,
}

impl Default for DualTrackScheduler {
    fn default() -> Self {
        // Default 40 ms slice keeps M2 Max System 1 audio within its 80 ms deadline.
        Self::new(40)
    }
}

impl DualTrackScheduler {
    pub fn new(max_prefill_slice_ms: u32) -> Self {
        assert!(max_prefill_slice_ms > 0, "max_prefill_slice_ms must be > 0");
        Self {
            max_prefill_slice_ms,
            next_seq: 0,
            queue: BinaryHeap::new(),
        }
    }

    pub fn max_prefill_slice_ms(&self) -> u32 {
        self.max_prefill_slice_ms
    }

    pub fn len(&self) -> usize {
        self.queue.len()
    }

    pub fn is_empty(&self) -> bool {
        self.queue.is_empty()
    }

    /// Enqueues a GPU task. Large `System2ChunkedPrefill` jobs are automatically split
    /// into slices no larger than `max_prefill_slice_ms`.
    pub fn enqueue(&mut self, task: GpuTask) -> u32 {
        if task.priority == WorkloadPriority::System2ChunkedPrefill
            && task.estimated_ms > self.max_prefill_slice_ms
        {
            let slice_count = task.estimated_ms.div_ceil(self.max_prefill_slice_ms);
            let mut remaining = task.estimated_ms;
            for idx in 0..slice_count {
                let slice_ms = remaining.min(self.max_prefill_slice_ms);
                remaining -= slice_ms;
                let seq = self.next_seq;
                self.next_seq += 1;
                self.queue.push(QueueEntry {
                    seq,
                    priority: task.priority,
                    slice: ScheduledSlice {
                        task_id: task.id,
                        priority: task.priority,
                        slice_index: idx,
                        slice_count,
                        slice_ms,
                        label: task.label.clone(),
                    },
                });
            }
            return slice_count;
        }

        let seq = self.next_seq;
        self.next_seq += 1;
        self.queue.push(QueueEntry {
            seq,
            priority: task.priority,
            slice: ScheduledSlice {
                task_id: task.id,
                priority: task.priority,
                slice_index: 0,
                slice_count: 1,
                slice_ms: task.estimated_ms,
                label: task.label,
            },
        });
        1
    }

    pub fn pop_next(&mut self) -> Option<ScheduledSlice> {
        self.queue.pop().map(|entry| entry.slice)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system1_always_preempts_system2_and_background() {
        let mut sched = DualTrackScheduler::default();
        sched.enqueue(GpuTask::new(
            WorkloadPriority::BackgroundMaintenance,
            20,
            "index",
        ));
        sched.enqueue(GpuTask::new(
            WorkloadPriority::System2ChunkedPrefill,
            100,
            "vlm_prefill",
        ));
        sched.enqueue(GpuTask::new(
            WorkloadPriority::System1DuplexAudio,
            15,
            "audio_frame_1",
        ));

        let first = sched.pop_next().unwrap();
        assert_eq!(first.priority, WorkloadPriority::System1DuplexAudio);
        assert_eq!(first.label, "audio_frame_1");

        // Enqueue another audio frame mid-prefill; it must jump ahead of remaining slices.
        sched.enqueue(GpuTask::new(
            WorkloadPriority::System1DuplexAudio,
            15,
            "audio_frame_2",
        ));
        let second = sched.pop_next().unwrap();
        assert_eq!(second.priority, WorkloadPriority::System1DuplexAudio);
        assert_eq!(second.label, "audio_frame_2");

        let third = sched.pop_next().unwrap();
        assert_eq!(third.priority, WorkloadPriority::System2ChunkedPrefill);
    }

    #[test]
    fn splits_large_system2_prefill_into_bounded_slices() {
        let mut sched = DualTrackScheduler::new(40);
        let slices = sched.enqueue(GpuTask::new(
            WorkloadPriority::System2ChunkedPrefill,
            105,
            "roi_prefill",
        ));
        assert_eq!(slices, 3);

        let s0 = sched.pop_next().unwrap();
        let s1 = sched.pop_next().unwrap();
        let s2 = sched.pop_next().unwrap();
        assert_eq!((s0.slice_index, s0.slice_count, s0.slice_ms), (0, 3, 40));
        assert_eq!((s1.slice_index, s1.slice_count, s1.slice_ms), (1, 3, 40));
        assert_eq!((s2.slice_index, s2.slice_count, s2.slice_ms), (2, 3, 25));
        assert!(sched.pop_next().is_none());
    }
}
