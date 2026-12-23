//! Local inference worker protocol, M2 Max 64GB resident memory budget validator,
//! backend trait definitions, and supervised worker restart policies.

pub mod backend;
pub mod budget;
pub mod protocol;
pub mod worker;

pub use backend::{BackendError, BackendHealth, DuplexOmniBackend, PlannerVlmBackend};
pub use budget::{BudgetError, BudgetReport, HardwareProfile, MemoryBudget, ModelAllocation};
pub use protocol::{
    ControlMessage, MAX_FRAME_BYTES, ProtocolError, ShmSlotDescriptor, decode_frame, encode_frame,
};
pub use worker::{RestartPolicy, WorkerConfig};
