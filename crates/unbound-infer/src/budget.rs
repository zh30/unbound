use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Hardware characteristics used to validate resident model budgets.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HardwareProfile {
    pub chip: String,
    pub unified_memory_gb: f32,
    pub bandwidth_gbps: f32,
    pub macos_wired_limit_gb: f32,
    pub safe_resident_cap_gb: f32,
}

impl HardwareProfile {
    /// Apple M2 Max 64GB unified memory profile (400 GB/s bandwidth).
    /// macOS default GPU wired limit is ~48 GB; safe resident cap keeps total <= 36 GB
    /// so macOS, IDE, and browser stay completely swap-free.
    pub fn m2_max_64gb() -> Self {
        Self {
            chip: "Apple M2 Max".to_owned(),
            unified_memory_gb: 64.0,
            bandwidth_gbps: 400.0,
            macos_wired_limit_gb: 48.0,
            safe_resident_cap_gb: 36.0,
        }
    }
}

/// Memory footprint of a single resident local model worker.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModelAllocation {
    pub role: String,
    pub model_id: String,
    pub engine: String,
    pub quantization: String,
    pub weights_gb: f32,
    pub kv_cache_gb: f32,
}

impl ModelAllocation {
    pub fn total_gb(&self) -> f32 {
        self.weights_gb + self.kv_cache_gb
    }
}

#[derive(Debug, Error, PartialEq)]
pub enum BudgetError {
    #[error(
        "resident model memory {total_gb:.1} GB exceeds safe cap {safe_cap_gb:.1} GB on {chip}"
    )]
    ExceedsSafeResidentCap {
        chip: String,
        total_gb: f32,
        safe_cap_gb: f32,
    },
    #[error(
        "resident model memory {total_gb:.1} GB exceeds macOS wired limit {wired_limit_gb:.1} GB"
    )]
    ExceedsWiredLimit { total_gb: f32, wired_limit_gb: f32 },
}

/// Summary report returned by `MemoryBudget::validate`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BudgetReport {
    pub total_resident_gb: f32,
    pub safe_cap_headroom_gb: f32,
    pub system_headroom_gb: f32,
    pub wired_limit_headroom_gb: f32,
}

/// Resident model pool budget for simultaneous System 1 + System 2 inference.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MemoryBudget {
    pub hardware: HardwareProfile,
    pub allocations: Vec<ModelAllocation>,
}

impl MemoryBudget {
    /// Default M2 Max 64GB allocation:
    /// - System 1 (`llama.cpp-omni` Metal): `MiniCPM-o 4.5` Q4_K_M (`9.0 GB`)
    /// - System 2 (`mlx-native`): `Qwen3-VL-30B-A3B` 4-bit MLX (`21.0 GB`)
    /// - Total resident: `30.0 GB` (leaving `34.0 GB` for macOS & desktop apps).
    pub fn m2_max_64gb_default() -> Self {
        Self {
            hardware: HardwareProfile::m2_max_64gb(),
            allocations: vec![
                ModelAllocation {
                    role: "System 1 (Full-Duplex Omni)".to_owned(),
                    model_id: "MiniCPM-o 4.5".to_owned(),
                    engine: "llama.cpp-omni (Metal)".to_owned(),
                    quantization: "Q4_K_M".to_owned(),
                    weights_gb: 6.2,
                    kv_cache_gb: 2.8,
                },
                ModelAllocation {
                    role: "System 2 (Planner & GUI Grounder)".to_owned(),
                    model_id: "Qwen3-VL-30B-A3B".to_owned(),
                    engine: "mlx-native (Metal)".to_owned(),
                    quantization: "4-bit MLX".to_owned(),
                    weights_gb: 17.5,
                    kv_cache_gb: 3.5,
                },
            ],
        }
    }

    pub fn total_resident_gb(&self) -> f32 {
        self.allocations.iter().map(ModelAllocation::total_gb).sum()
    }

    pub fn validate(&self) -> Result<BudgetReport, BudgetError> {
        let total = self.total_resident_gb();
        if total > self.hardware.macos_wired_limit_gb {
            return Err(BudgetError::ExceedsWiredLimit {
                total_gb: total,
                wired_limit_gb: self.hardware.macos_wired_limit_gb,
            });
        }
        if total > self.hardware.safe_resident_cap_gb {
            return Err(BudgetError::ExceedsSafeResidentCap {
                chip: self.hardware.chip.clone(),
                total_gb: total,
                safe_cap_gb: self.hardware.safe_resident_cap_gb,
            });
        }
        Ok(BudgetReport {
            total_resident_gb: total,
            safe_cap_headroom_gb: self.hardware.safe_resident_cap_gb - total,
            system_headroom_gb: self.hardware.unified_memory_gb - total,
            wired_limit_headroom_gb: self.hardware.macos_wired_limit_gb - total,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn m2_max_64gb_default_budget_validates_with_headroom() {
        let budget = MemoryBudget::m2_max_64gb_default();
        let report = budget.validate().expect("default budget must pass");
        assert!((report.total_resident_gb - 30.0).abs() < 1e-4);
        assert!((report.safe_cap_headroom_gb - 6.0).abs() < 1e-4);
        assert!((report.system_headroom_gb - 34.0).abs() < 1e-4);
        assert!((report.wired_limit_headroom_gb - 18.0).abs() < 1e-4);
    }

    #[test]
    fn oversized_budget_fails_validation() {
        let mut budget = MemoryBudget::m2_max_64gb_default();
        budget.allocations.push(ModelAllocation {
            role: "Extra".to_owned(),
            model_id: "Dense-32B".to_owned(),
            engine: "mlx-native".to_owned(),
            quantization: "4-bit".to_owned(),
            weights_gb: 14.0,
            kv_cache_gb: 2.0,
        });
        assert!(matches!(
            budget.validate(),
            Err(BudgetError::ExceedsSafeResidentCap { .. })
        ));

        budget.allocations[2].weights_gb = 22.0;
        assert!(matches!(
            budget.validate(),
            Err(BudgetError::ExceedsWiredLimit { .. })
        ));
    }
}
