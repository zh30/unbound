use std::time::Duration;

use serde::{Deserialize, Serialize};

/// Launch configuration for a crash-isolated local inference worker process.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkerConfig {
    pub name: String,
    pub binary_path: String,
    pub args: Vec<String>,
    pub socket_path: String,
    pub max_restarts: u32,
}

/// Bounded exponential backoff policy for restarting crashed Metal/MLX workers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RestartPolicy {
    pub initial_backoff: Duration,
    pub max_backoff: Duration,
    pub max_attempts: u32,
}

impl Default for RestartPolicy {
    fn default() -> Self {
        Self {
            initial_backoff: Duration::from_millis(150),
            max_backoff: Duration::from_secs(5),
            max_attempts: 5,
        }
    }
}

impl RestartPolicy {
    /// Returns the delay before retry `attempt` (1-indexed), or `None` once exhausted.
    pub fn backoff_for_attempt(&self, attempt: u32) -> Option<Duration> {
        if attempt == 0 || attempt > self.max_attempts {
            return None;
        }
        let shift = (attempt - 1).min(16);
        let scaled = self
            .initial_backoff
            .saturating_mul(1u32.checked_shl(shift).unwrap_or(u32::MAX));
        Some(scaled.min(self.max_backoff))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computes_bounded_exponential_backoff_and_stops_at_max() {
        let policy = RestartPolicy {
            initial_backoff: Duration::from_millis(100),
            max_backoff: Duration::from_millis(500),
            max_attempts: 4,
        };
        assert_eq!(policy.backoff_for_attempt(0), None);
        assert_eq!(
            policy.backoff_for_attempt(1),
            Some(Duration::from_millis(100))
        );
        assert_eq!(
            policy.backoff_for_attempt(2),
            Some(Duration::from_millis(200))
        );
        assert_eq!(
            policy.backoff_for_attempt(3),
            Some(Duration::from_millis(400))
        );
        assert_eq!(
            policy.backoff_for_attempt(4),
            Some(Duration::from_millis(500))
        );
        assert_eq!(policy.backoff_for_attempt(5), None);
    }
}
