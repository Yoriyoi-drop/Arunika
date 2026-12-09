//! Differential Oracle - Perbandingan baseline untuk deteksi regresi.
//!
//! Membandingkan metrik saat ini dengan baseline yang telah ditetapkan
//! untuk mendeteksi regresi performa dan perilaku.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Hasil pemeriksaan differential oracle.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DifferentialCheckResult {
    pub has_regression: bool,
    pub metric_name: String,
    pub baseline_value: f64,
    pub current_value: f64,
    pub delta_percent: f64,
    pub threshold_percent: f64,
}

/// Oracle differential untuk perbandingan baseline.
pub struct DifferentialOracle {
    baselines: HashMap<String, BaselineMetric>,
    #[allow(dead_code)]
    max_samples: usize,
    regression_threshold_percent: f64,
}

/// Metrik baseline.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BaselineMetric {
    pub name: String,
    pub value: f64,
    pub unit: String,
    pub established_at: u64,
    pub sample_count: u64,
}

/// Snapshot metrik untuk perbandingan.
#[derive(Debug, Clone)]
pub struct MetricSnapshot {
    pub name: String,
    pub value: f64,
    pub unit: String,
}

impl DifferentialOracle {
    /// Buat oracle differential baru.
    pub fn new() -> Self {
        Self {
            baselines: HashMap::new(),
            max_samples: 1000,
            regression_threshold_percent: 15.0,
        }
    }

    /// Set threshold persentase regresi.
    pub fn set_regression_threshold(&mut self, percent: f64) {
        self.regression_threshold_percent = percent;
    }

    /// Set baseline metrik.
    pub fn set_baseline(&mut self, name: String, value: f64, unit: String, cycle: u64) {
        self.baselines.insert(
            name.clone(),
            BaselineMetric {
                name,
                value,
                unit,
                established_at: cycle,
                sample_count: 1,
            },
        );
    }

    /// Update baseline dengan sampel baru (moving average).
    pub fn update_baseline(&mut self, name: String, value: f64, unit: String, cycle: u64) {
        if let Some(existing) = self.baselines.get_mut(&name) {
            let n = existing.sample_count as f64;
            existing.value = (existing.value * n + value) / (n + 1.0);
            existing.unit = unit;
            existing.sample_count += 1;
            existing.established_at = cycle;
        } else {
            self.set_baseline(name, value, unit, cycle);
        }
    }

    /// Periksa apakah ada regresi dibanding baseline.
    pub fn check(
        &mut self,
        current: &arunika_fuzz_worker_supervisor::CycleResult,
    ) -> Option<DifferentialCheckResult> {
        let mut anomalies: Vec<DifferentialCheckResult> = Vec::new();

        // Bandingkan RSS
        if let Some(baseline) = self.baselines.get("rss_mib") {
            let delta_percent =
                (current.rss_mib - baseline.value) / baseline.value.max(0.001) * 100.0;
            if delta_percent > self.regression_threshold_percent {
                anomalies.push(DifferentialCheckResult {
                    has_regression: true,
                    metric_name: "rss_mib".to_string(),
                    baseline_value: baseline.value,
                    current_value: current.rss_mib,
                    delta_percent,
                    threshold_percent: self.regression_threshold_percent,
                });
            }
        }

        // Bandingkan CPU
        if let Some(baseline) = self.baselines.get("cpu_percent") {
            let delta_percent =
                (current.cpu_percent - baseline.value) / baseline.value.max(0.001) * 100.0;
            if delta_percent > self.regression_threshold_percent {
                anomalies.push(DifferentialCheckResult {
                    has_regression: true,
                    metric_name: "cpu_percent".to_string(),
                    baseline_value: baseline.value,
                    current_value: current.cpu_percent,
                    delta_percent,
                    threshold_percent: self.regression_threshold_percent,
                });
            }
        }

        // Bandingkan FD
        if let Some(baseline) = self.baselines.get("fd_count") {
            let delta = current.fd_count as i64 - baseline.value as i64;
            if delta > 0
                && (delta as f64 / baseline.value.max(1.0)) * 100.0
                    > self.regression_threshold_percent
            {
                anomalies.push(DifferentialCheckResult {
                    has_regression: true,
                    metric_name: "fd_count".to_string(),
                    baseline_value: baseline.value,
                    current_value: current.fd_count as f64,
                    delta_percent: (delta as f64 / baseline.value.max(1.0)) * 100.0,
                    threshold_percent: self.regression_threshold_percent,
                });
            }
        }

        if anomalies.is_empty() {
            None
        } else {
            Some(anomalies.into_iter().next().unwrap())
        }
    }

    /// Dapatkan semua baseline.
    pub fn baselines(&self) -> &HashMap<String, BaselineMetric> {
        &self.baselines
    }

    /// Jumlah baseline.
    pub fn len(&self) -> usize {
        self.baselines.len()
    }

    pub fn is_empty(&self) -> bool {
        self.baselines.is_empty()
    }
}

impl Default for DifferentialOracle {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    #[test]
    fn detect_rss_regression() {
        let mut oracle = DifferentialOracle::new();
        oracle.set_regression_threshold(10.0);
        oracle.set_baseline("rss_mib".to_string(), 100.0, "MiB".to_string(), 0);

        let current = arunika_fuzz_worker_supervisor::CycleResult {
            cycle: 100,
            worker_id: arunika_fuzz_worker_supervisor::WorkerId(Uuid::new_v4()),
            duration_ms: 100,
            rss_mib: 130.0,
            pss_mib: 100.0,
            fd_count: 25,
            thread_count: 8,
            cpu_percent: 15.0,
            new_coverage: true,
            anomalies: Vec::new(),
            crash_info: None,
        };

        let result = oracle.check(&current);
        assert!(result.is_some());
        let anomaly = result.unwrap();
        assert!(anomaly.has_regression);
        assert_eq!(anomaly.metric_name, "rss_mib");
        assert!(anomaly.delta_percent > 10.0);
    }

    #[test]
    fn no_regression() {
        let mut oracle = DifferentialOracle::new();
        oracle.set_regression_threshold(10.0);
        oracle.set_baseline("rss_mib".to_string(), 100.0, "MiB".to_string(), 0);

        let current = arunika_fuzz_worker_supervisor::CycleResult {
            cycle: 100,
            worker_id: arunika_fuzz_worker_supervisor::WorkerId(Uuid::new_v4()),
            duration_ms: 100,
            rss_mib: 105.0,
            pss_mib: 80.0,
            fd_count: 25,
            thread_count: 8,
            cpu_percent: 15.0,
            new_coverage: true,
            anomalies: Vec::new(),
            crash_info: None,
        };

        let result = oracle.check(&current);
        assert!(result.is_none());
    }
}
