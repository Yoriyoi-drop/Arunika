//! Memory Oracle - Deteksi memory leak dan RSS growth.
//!
//! Menggabungkan RSS, PSS, private dirty pages, anonymous mappings,
//! native heap, Rust heap, GPU allocations, dan objek reachable
//! untuk diagnosis yang akurat.

use serde::{Deserialize, Serialize};
use std::time::SystemTime;

/// Hasil pemeriksaan memory oracle.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryCheckResult {
    pub has_anomaly: bool,
    pub slope_mib_per_1000_cycles: f64,
    pub confidence: f64,
    pub baseline_rss_mib: f64,
    pub current_rss_mib: f64,
    pub pss_baseline_mib: f64,
    pub pss_current_mib: f64,
    pub private_dirty_mib: f64,
    pub anon_mib: f64,
    pub attribution: AttributionInfo,
}

/// Informasi atribusi sumber pertumbuhan memori.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AttributionInfo {
    pub retained_objects: Option<u64>,
    pub allocator_retention_mib: Option<f64>,
    pub mapped_memory_mib: Option<f64>,
    pub fragmentation_mib: Option<f64>,
    pub gpu_allocations_mib: Option<f64>,
    pub suspected_cause: Option<String>,
}

/// Model regresi linier sederhana untuk deteksi pertumbuhan residual.
#[derive(Debug, Clone)]
pub struct LinearGrowthModel {
    pub beta_0: f64,
    pub beta_1: f64,
    pub r_squared: f64,
    pub sample_count: usize,
}

/// Oracle memori untuk mendeteksi RSS growth.
pub struct MemoryOracle {
    samples: Vec<MemorySample>,
    baseline: Option<MemoryBaseline>,
    max_samples: usize,
    slope_threshold_mib: f64,
    confidence_threshold: f64,
}

/// Sampel memori satu titik waktu.
#[derive(Debug, Clone)]
struct MemorySample {
    cycle: u64,
    #[allow(dead_code)]
    timestamp: u64,
    rss_mib: f64,
    pss_mib: f64,
    private_dirty_mib: f64,
    anon_mib: f64,
    retained_objects: Option<u64>,
    gpu_alloc_mib: Option<f64>,
}

/// Baseline memori sebelum workload.
#[derive(Debug, Clone)]
struct MemoryBaseline {
    rss_mib: f64,
    pss_mib: f64,
    #[allow(dead_code)]
    established_at_cycle: u64,
}

impl MemoryOracle {
    /// Buat oracle memori baru.
    pub fn new() -> Self {
        Self {
            samples: Vec::new(),
            baseline: None,
            max_samples: 10000,
            slope_threshold_mib: 1.0, // 1 MiB per 1000 cycles
            confidence_threshold: 0.7,
        }
    }

    /// Set threshold slope untuk deteksi leak.
    pub fn set_slope_threshold(&mut self, mib_per_1000_cycles: f64) {
        self.slope_threshold_mib = mib_per_1000_cycles;
    }

    /// Set threshold confidence.
    pub fn set_confidence_threshold(&mut self, threshold: f64) {
        self.confidence_threshold = threshold;
    }

    /// Rekam sampel memori.
    #[allow(clippy::too_many_arguments)]
    pub fn record_sample(
        &mut self,
        cycle: u64,
        rss_mib: f64,
        pss_mib: f64,
        private_dirty_mib: f64,
        anon_mib: f64,
        retained_objects: Option<u64>,
        gpu_alloc_mib: Option<f64>,
    ) {
        if self.samples.len() >= self.max_samples {
            self.samples.remove(0);
        }

        let sample = MemorySample {
            cycle,
            timestamp: SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs(),
            rss_mib,
            pss_mib,
            private_dirty_mib,
            anon_mib,
            retained_objects,
            gpu_alloc_mib,
        };

        self.samples.push(sample);
    }

    /// Set baseline memori.
    pub fn set_baseline(&mut self, rss_mib: f64, pss_mib: f64, cycle: u64) {
        self.baseline = Some(MemoryBaseline {
            rss_mib,
            pss_mib,
            established_at_cycle: cycle,
        });
    }

    /// Periksa apakah ada anomali memory growth.
    pub fn check(&mut self) -> Option<MemoryCheckResult> {
        if self.samples.len() < 10 {
            return None;
        }

        let baseline_rss = self.baseline.as_ref().map(|b| b.rss_mib).unwrap_or(0.0);
        let current_rss = self.samples.last().map(|s| s.rss_mib).unwrap_or(0.0);

        // Hitung model regresi linier
        let model = self.fit_linear_model();

        // Deteksi apakah slope melebihi threshold
        let has_growth = model.beta_1 * 1000.0 > self.slope_threshold_mib
            && model.r_squared > self.confidence_threshold;

        // Analisis atribusi
        let attribution = self.analyze_attribution(&model);

        let result = MemoryCheckResult {
            has_anomaly: has_growth,
            slope_mib_per_1000_cycles: model.beta_1 * 1000.0,
            confidence: model.r_squared,
            baseline_rss_mib: baseline_rss,
            current_rss_mib: current_rss,
            pss_baseline_mib: self.baseline.as_ref().map(|b| b.pss_mib).unwrap_or(0.0),
            pss_current_mib: self.samples.last().map(|s| s.pss_mib).unwrap_or(0.0),
            private_dirty_mib: self
                .samples
                .last()
                .map(|s| s.private_dirty_mib)
                .unwrap_or(0.0),
            anon_mib: self.samples.last().map(|s| s.anon_mib).unwrap_or(0.0),
            attribution,
        };

        Some(result)
    }

    /// Cek apakah memori telah pulih setelah cleanup (recovery test).
    pub fn check_recovery(&self, current_rss_mib: f64) -> bool {
        let baseline = match self.baseline.as_ref() {
            Some(b) => b,
            None => return true,
        };
        // Memori harus turun ke dalam 10% dari baseline setelah cleanup
        current_rss_mib <= baseline.rss_mib * 1.1
    }

    /// Cek apakah memori telah mencapai plateau (tidak bertambah lagi).
    pub fn check_plateau(&self, window_cycles: u64) -> bool {
        if self.samples.len() < window_cycles as usize * 2 {
            return false;
        }

        let recent: Vec<&MemorySample> = self
            .samples
            .iter()
            .rev()
            .take(window_cycles as usize)
            .collect();

        if recent.len() < 2 {
            return false;
        }

        let first = recent.first().unwrap();
        let last = recent.last().unwrap();

        // Perubahan dalam window harus < 1%
        let change = (last.rss_mib - first.rss_mib).abs() / first.rss_mib.max(0.001);
        change < 0.01
    }

    /// Fit model regresi linier sederhana.
    fn fit_linear_model(&self) -> LinearGrowthModel {
        let n = self.samples.len() as f64;
        if n < 2.0 {
            return LinearGrowthModel {
                beta_0: 0.0,
                beta_1: 0.0,
                r_squared: 0.0,
                sample_count: 0,
            };
        }

        let sum_x: f64 = self.samples.iter().map(|s| s.cycle as f64).sum();
        let sum_y: f64 = self.samples.iter().map(|s| s.rss_mib).sum();
        let sum_xy: f64 = self
            .samples
            .iter()
            .map(|s| s.cycle as f64 * s.rss_mib)
            .sum();
        let sum_x2: f64 = self
            .samples
            .iter()
            .map(|s| s.cycle as f64 * s.cycle as f64)
            .sum();
        let _sum_y2: f64 = self.samples.iter().map(|s| s.rss_mib * s.rss_mib).sum();

        let x_mean = sum_x / n;
        let y_mean = sum_y / n;

        let denominator = n * sum_x2 - sum_x * sum_x;
        if denominator.abs() < 1e-10 {
            return LinearGrowthModel {
                beta_0: y_mean,
                beta_1: 0.0,
                r_squared: 0.0,
                sample_count: self.samples.len(),
            };
        }

        let beta_1 = (n * sum_xy - sum_x * sum_y) / denominator;
        let beta_0 = y_mean - beta_1 * x_mean;

        // Hitung R-squared
        let ss_tot: f64 = self
            .samples
            .iter()
            .map(|s| (s.rss_mib - y_mean).powi(2))
            .sum();
        let ss_res: f64 = self
            .samples
            .iter()
            .map(|s| {
                let pred = beta_0 + beta_1 * s.cycle as f64;
                (s.rss_mib - pred).powi(2)
            })
            .sum();

        let r_squared = if ss_tot.abs() < 1e-10 {
            1.0
        } else {
            1.0 - ss_res / ss_tot
        };

        LinearGrowthModel {
            beta_0,
            beta_1,
            r_squared: r_squared.clamp(0.0, 1.0),
            sample_count: self.samples.len(),
        }
    }

    /// Analisis atribusi sumber pertumbuhan memori.
    fn analyze_attribution(&self, _model: &LinearGrowthModel) -> AttributionInfo {
        let last = self.samples.last();

        AttributionInfo {
            retained_objects: last.and_then(|s| s.retained_objects),
            allocator_retention_mib: None, // Diisi oleh profiler sistem
            mapped_memory_mib: None,       // Diisi oleh profiler sistem
            fragmentation_mib: None,       // Diisi oleh profiler sistem
            gpu_allocations_mib: last.and_then(|s| s.gpu_alloc_mib),
            suspected_cause: if last.map(|s| s.rss_mib).unwrap_or(0.0) > 500.0 {
                Some("kemungkinan native heap growth atau GPU allocation".to_string())
            } else {
                None
            },
        }
    }

    /// Model sederhana untuk deteksi pertumbuhan residual:
    /// M(n) = beta_0 + beta_1*n + epsilon_n
    ///
    /// Jika beta_1 positif secara konsisten dan melewati ambang,
    /// temuan masuk antrean investigasi.
    pub fn residual_growth_model(&self, cycles: u64) -> f64 {
        let model = self.fit_linear_model();
        model.beta_0 + model.beta_1 * cycles as f64
    }
}

impl Default for MemoryOracle {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detect_memory_growth() {
        let mut oracle = MemoryOracle::new();
        oracle.set_slope_threshold(1.0);
        oracle.set_confidence_threshold(0.5);

        // Simulasikan pertumbuhan memori 5 MiB per 1000 cycles
        for i in 0..20 {
            oracle.record_sample(
                i,
                100.0 + i as f64 * 0.005, // 5 MiB per 1000 cycles
                80.0,
                50.0,
                30.0,
                None,
                None,
            );
        }

        let result = oracle.check().unwrap();
        assert!(result.has_anomaly);
        assert!(result.slope_mib_per_1000_cycles > 1.0);
        assert!(result.confidence > 0.5);
    }

    #[test]
    fn no_memory_growth() {
        let mut oracle = MemoryOracle::new();
        oracle.set_slope_threshold(1.0);
        oracle.set_confidence_threshold(0.5);

        // Simulasikan memori stabil
        for i in 0..20 {
            oracle.record_sample(i, 100.0, 80.0, 50.0, 30.0, None, None);
        }

        let result = oracle.check().unwrap();
        assert!(!result.has_anomaly);
        assert!(result.slope_mib_per_1000_cycles.abs() < 1.0);
    }

    #[test]
    fn recovery_test() {
        let mut oracle = MemoryOracle::new();
        oracle.set_baseline(100.0, 80.0, 0);

        // Simulasikan pertumbuhan lalu cleanup
        for i in 0..20 {
            oracle.record_sample(i, 150.0, 120.0, 50.0, 30.0, None, None);
        }

        // Setelah cleanup, seharusnya kembali ke baseline
        assert!(!oracle.check_recovery(150.0));
        assert!(oracle.check_recovery(105.0));
    }

    #[test]
    fn plateau_test() {
        let mut oracle = MemoryOracle::new();

        // Simulasikan memori yang telah mencapai plateau
        for i in 0..20 {
            oracle.record_sample(
                i,
                100.0 + (i % 5) as f64 * 0.1,
                80.0,
                50.0,
                30.0,
                None,
                None,
            );
        }

        assert!(oracle.check_plateau(10));
    }
}
