//! Anomaly Ranker - Peringkat anomali berdasarkan prioritas.
//!
//! Menggunakan skoring untuk memaksimalkan temuan bernilai tinggi per satuan waktu.
//!
//! Skor prioritas kandidat:
//! S(x) = w_c*C(x) + w_m*M(x) + w_r*R(x) + w_n*N(x) - w_d*D(x)

use arunika_fuzz_worker_supervisor::AnomalySignal;
use serde::{Deserialize, Serialize};

/// Skor prioritas untuk kandidat temuan.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum FindingPriority {
    /// P0: Safety (crash, panic, memory corruption, dll.)
    P0 = 0,
    /// P1: Leak (RSS growth, heap retention, FD/thread leaks, dll.)
    P1 = 1,
    /// P2: Performance (FPS regression, tail latency, CPU spin, dll.)
    P2 = 2,
    /// P3: Coverage (API baru, state baru, jalur error, dll.)
    P3 = 3,
}

/// Hasil ranking anomali.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RankedAnomaly {
    pub anomaly: AnomalySignal,
    pub score: f64,
    pub priority: FindingPriority,
    pub reason: String,
}

/// Bobot komponen skor prioritas.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PriorityWeights {
    pub coverage_weight: f64,    // C(x): coverage baru
    pub memory_weight: f64,      // M(x): sinyal pertumbuhan memori
    pub performance_weight: f64, // R(x): sinyal regresi performa
    pub novelty_weight: f64,     // N(x): kebaruan state atau urutan event
    pub cost_weight: f64,        // D(x): biaya eksekusi
}

impl Default for PriorityWeights {
    fn default() -> Self {
        Self {
            coverage_weight: 1.0,
            memory_weight: 2.0,
            performance_weight: 1.5,
            novelty_weight: 1.0,
            cost_weight: 0.5,
        }
    }
}

/// Anomaly Ranker untuk mengurutkan anomali berdasarkan prioritas.
pub struct AnomalyRanker {
    weights: PriorityWeights,
    history: Vec<RankedAnomaly>,
    max_history: usize,
}

impl AnomalyRanker {
    /// Buat ranker baru.
    pub fn new() -> Self {
        Self {
            weights: PriorityWeights::default(),
            history: Vec::new(),
            max_history: 10000,
        }
    }

    /// Set bobot prioritas.
    pub fn set_weights(&mut self, weights: PriorityWeights) {
        self.weights = weights;
    }

    /// Peringkat anomali berdasarkan skor prioritas.
    pub fn rank(&mut self, anomalies: &[AnomalySignal]) -> Vec<RankedAnomaly> {
        let mut ranked: Vec<RankedAnomaly> = anomalies
            .iter()
            .map(|anomaly| self.score_anomaly(anomaly))
            .collect();

        // Urutkan berdasarkan skor (tinggi dulu)
        ranked.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap());

        // Simpan ke history
        for anomaly in &ranked {
            if self.history.len() >= self.max_history {
                self.history.remove(0);
            }
            self.history.push(anomaly.clone());
        }

        ranked
    }

    /// Skor satu anomali.
    fn score_anomaly(&self, anomaly: &AnomalySignal) -> RankedAnomaly {
        let (priority, base_score, reason) = match anomaly {
            AnomalySignal::Crash {
                crash_type,
                message,
            } => (
                FindingPriority::P0,
                100.0,
                format!("Crash: {} - {}", crash_type, message),
            ),
            AnomalySignal::MemoryGrowth {
                mib_per_1000_cycles,
            } => {
                let score = (*mib_per_1000_cycles * self.weights.memory_weight).min(100.0);
                (
                    FindingPriority::P1,
                    score,
                    format!("Memory growth: {:.2} MiB/1000 cycles", mib_per_1000_cycles),
                )
            }
            AnomalySignal::ResourceLeak {
                resource_type,
                delta,
            } => {
                let score = (delta.abs() as f64 * self.weights.memory_weight * 0.5).min(100.0);
                (
                    FindingPriority::P1,
                    score,
                    format!("Resource leak: {} delta={}", resource_type, delta),
                )
            }
            AnomalySignal::FpsRegression { fps_drop_percent } => {
                let score = (*fps_drop_percent * self.weights.performance_weight).min(100.0);
                (
                    FindingPriority::P2,
                    score,
                    format!("FPS regression: {:.1}% drop", fps_drop_percent),
                )
            }
            AnomalySignal::CpuSpin { percent } => {
                let score = (*percent * self.weights.performance_weight * 0.5).min(100.0);
                (
                    FindingPriority::P2,
                    score,
                    format!("CPU spin: {:.1}%", percent),
                )
            }
            AnomalySignal::LatencySpike { latency_ms, pct } => {
                let score = ((*latency_ms as f64 * 0.1 + *pct as f64 * 0.5)
                    * self.weights.performance_weight)
                    .min(100.0);
                (
                    FindingPriority::P2,
                    score,
                    format!("Latency spike: {}ms ({:.1}%)", latency_ms, pct),
                )
            }
        };

        // Faktor novelty dan cost (disederhanakan)
        let novelty_score = 1.0; // Placeholder
        let cost_score = 1.0; // Placeholder

        let final_score = base_score + novelty_score * self.weights.novelty_weight
            - cost_score * self.weights.cost_weight;

        RankedAnomaly {
            anomaly: anomaly.clone(),
            score: final_score.max(0.0),
            priority,
            reason,
        }
    }

    /// Dapatkan top-N anomali dengan prioritas tertinggi.
    pub fn top_n(&self, n: usize) -> Vec<&RankedAnomaly> {
        let mut sorted: Vec<&RankedAnomaly> = self.history.iter().collect();
        sorted.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap());
        sorted.into_iter().take(n).collect()
    }

    /// Dapatkan anomali dengan prioritas P0/P1.
    pub fn critical_anomalies(&self) -> Vec<&RankedAnomaly> {
        self.history
            .iter()
            .filter(|a| matches!(a.priority, FindingPriority::P0 | FindingPriority::P1))
            .collect()
    }

    /// Jumlah riwayat.
    pub fn len(&self) -> usize {
        self.history.len()
    }

    pub fn is_empty(&self) -> bool {
        self.history.is_empty()
    }
}

impl Default for AnomalyRanker {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rank_crash_as_p0() {
        let mut ranker = AnomalyRanker::new();
        let anomaly = AnomalySignal::Crash {
            crash_type: "NullPointerException".to_string(),
            message: "null deref in native code".to_string(),
        };

        let ranked = ranker.rank(&[anomaly]);
        assert_eq!(ranked.len(), 1);
        assert_eq!(ranked[0].priority, FindingPriority::P0);
        assert!(ranked[0].score > 50.0);
    }

    #[test]
    fn rank_memory_growth_as_p1() {
        let mut ranker = AnomalyRanker::new();
        let anomaly = AnomalySignal::MemoryGrowth {
            mib_per_1000_cycles: 10.0,
        };

        let ranked = ranker.rank(&[anomaly]);
        assert_eq!(ranked[0].priority, FindingPriority::P1);
        assert!(ranked[0].score > 0.0);
    }

    #[test]
    fn rank_fps_regression_as_p2() {
        let mut ranker = AnomalyRanker::new();
        let anomaly = AnomalySignal::FpsRegression {
            fps_drop_percent: 30.0,
        };

        let ranked = ranker.rank(&[anomaly]);
        assert_eq!(ranked[0].priority, FindingPriority::P2);
    }

    #[test]
    fn sort_by_score() {
        let mut ranker = AnomalyRanker::new();

        let crash = AnomalySignal::Crash {
            crash_type: "Test".to_string(),
            message: "Test crash".to_string(),
        };
        let fps = AnomalySignal::FpsRegression {
            fps_drop_percent: 5.0,
        };

        let ranked = ranker.rank(&[fps, crash]);
        assert_eq!(ranked[0].priority, FindingPriority::P0);
        assert_eq!(ranked[1].priority, FindingPriority::P2);
    }

    #[test]
    fn critical_anomalies_filter() {
        let mut ranker = AnomalyRanker::new();

        let crash = AnomalySignal::Crash {
            crash_type: "Test".to_string(),
            message: "Test".to_string(),
        };
        let memory = AnomalySignal::MemoryGrowth {
            mib_per_1000_cycles: 5.0,
        };
        let fps = AnomalySignal::FpsRegression {
            fps_drop_percent: 10.0,
        };

        ranker.rank(&[crash, memory, fps]);
        let critical = ranker.critical_anomalies();
        assert_eq!(critical.len(), 2);
    }
}
