//! Telemetry Core - Pengumpulan dan agregasi metrik sistem.
//!
//! Mengumpulkan RSS, PSS, heap, FD, threads, CPU, FPS, frame time,
//! alokasi, GPU, dan metrik sistem lainnya selama eksekusi fuzzing.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Rekam metrik satu titik waktu.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TelemetrySample {
    pub timestamp: u64,
    pub worker_id: Option<uuid::Uuid>,
    pub rss_mib: f64,
    pub pss_mib: f64,
    pub private_dirty_mib: f64,
    pub anon_mib: f64,
    pub file_mib: f64,
    pub heap_alloc_mib: f64,
    pub heap_live_mib: f64,
    pub gpu_alloc_mib: f64,
    pub fd_count: u64,
    pub thread_count: u64,
    pub cpu_percent: f64,
    pub fps: Option<f64>,
    pub frame_time_p50_ms: Option<f64>,
    pub frame_time_p99_ms: Option<f64>,
    pub dropped_frames: u64,
    pub missed_vsync: u64,
    pub jank_duration_ms: u64,
}

/// Core telemetry untuk agregasi data.
pub struct TelemetryCore {
    samples: Vec<TelemetrySample>,
    max_samples: usize,
    baselines: HashMap<String, Baseline>,
    current_worker: Option<uuid::Uuid>,
}

/// Baseline untuk perbandingan.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Baseline {
    pub rss_mib: f64,
    pub pss_mib: f64,
    pub fd_count: u64,
    pub thread_count: u64,
    pub cpu_percent: f64,
    pub established_at: u64,
}

impl TelemetryCore {
    /// Buat telemetry core baru.
    pub fn new() -> Self {
        Self {
            samples: Vec::new(),
            max_samples: 100000,
            baselines: HashMap::new(),
            current_worker: None,
        }
    }

    /// Rekam satu sample telemetry.
    pub fn record_sample(&mut self, sample: TelemetrySample) {
        if self.samples.len() >= self.max_samples {
            self.samples.remove(0);
        }
        self.samples.push(sample);
    }

    /// Rekam siklus eksekusi (dari worker supervisor).
    pub fn record_cycle(&mut self, result: &arunika_fuzz_worker_supervisor::CycleResult) {
        let sample = TelemetrySample {
            timestamp: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs(),
            worker_id: Some(result.worker_id.0),
            rss_mib: result.rss_mib,
            pss_mib: result.pss_mib,
            private_dirty_mib: 0.0,
            anon_mib: 0.0,
            file_mib: 0.0,
            heap_alloc_mib: 0.0,
            heap_live_mib: 0.0,
            gpu_alloc_mib: 0.0,
            fd_count: result.fd_count,
            thread_count: result.thread_count,
            cpu_percent: result.cpu_percent,
            fps: None,
            frame_time_p50_ms: None,
            frame_time_p99_ms: None,
            dropped_frames: 0,
            missed_vsync: 0,
            jank_duration_ms: 0,
        };
        self.record_sample(sample);
    }

    /// Set baseline untuk perbandingan.
    pub fn set_baseline(&mut self, worker_id: uuid::Uuid, baseline: Baseline) {
        self.baselines.insert(worker_id.to_string(), baseline);
    }

    /// Dapatkan baseline untuk worker.
    pub fn get_baseline(&self, worker_id: uuid::Uuid) -> Option<&Baseline> {
        self.baselines.get(&worker_id.to_string())
    }

    /// Dapatkan semua sample.
    pub fn samples(&self) -> &[TelemetrySample] {
        &self.samples
    }

    /// Hitung rata-rata RSS dalam window waktu.
    pub fn avg_rss_window(&self, window_secs: u64) -> Option<f64> {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let cutoff = now.saturating_sub(window_secs);

        let samples: Vec<&TelemetrySample> = self
            .samples
            .iter()
            .filter(|s| s.timestamp >= cutoff)
            .collect();

        if samples.is_empty() {
            return None;
        }

        let sum: f64 = samples.iter().map(|s| s.rss_mib).sum();
        Some(sum / samples.len() as f64)
    }

    /// Hitung pertumbuhan RSS dari baseline.
    pub fn rss_growth_from_baseline(&self, worker_id: uuid::Uuid) -> Option<f64> {
        let baseline = self.baselines.get(&worker_id.to_string())?;
        let recent = self.avg_rss_window(60)?;
        Some(recent - baseline.rss_mib)
    }

    /// Hitung rata-rata FPS.
    pub fn avg_fps(&self) -> Option<f64> {
        let samples: Vec<&TelemetrySample> =
            self.samples.iter().filter(|s| s.fps.is_some()).collect();

        if samples.is_empty() {
            return None;
        }

        let sum: f64 = samples.iter().map(|s| s.fps.unwrap()).sum();
        Some(sum / samples.len() as f64)
    }

    /// Hitung p99 frame time.
    pub fn frame_time_p99(&self) -> Option<f64> {
        let mut times: Vec<f64> = self
            .samples
            .iter()
            .filter_map(|s| s.frame_time_p99_ms)
            .collect();

        if times.is_empty() {
            return None;
        }

        times.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let idx = (times.len() as f64 * 0.99) as usize - 1;
        times.get(idx).copied()
    }

    /// Jumlah total sample.
    pub fn len(&self) -> usize {
        self.samples.len()
    }

    pub fn is_empty(&self) -> bool {
        self.samples.is_empty()
    }

    /// Set worker saat ini.
    pub fn set_current_worker(&mut self, worker_id: uuid::Uuid) {
        self.current_worker = Some(worker_id);
    }

    /// Dapatkan worker saat ini.
    pub fn current_worker(&self) -> Option<uuid::Uuid> {
        self.current_worker
    }
}

impl Default for TelemetryCore {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn record_and_retrieve_sample() {
        let mut telemetry = TelemetryCore::new();
        let worker_id = uuid::Uuid::new_v4();

        let sample = TelemetrySample {
            timestamp: 1000,
            worker_id: Some(worker_id),
            rss_mib: 100.0,
            pss_mib: 80.0,
            private_dirty_mib: 50.0,
            anon_mib: 30.0,
            file_mib: 20.0,
            heap_alloc_mib: 40.0,
            heap_live_mib: 35.0,
            gpu_alloc_mib: 10.0,
            fd_count: 25,
            thread_count: 8,
            cpu_percent: 15.0,
            fps: Some(60.0),
            frame_time_p50_ms: Some(16.0),
            frame_time_p99_ms: Some(33.0),
            dropped_frames: 2,
            missed_vsync: 1,
            jank_duration_ms: 50,
        };

        telemetry.record_sample(sample);
        assert_eq!(telemetry.len(), 1);
    }

    #[test]
    fn avg_rss_window() {
        let mut telemetry = TelemetryCore::new();
        let worker_id = uuid::Uuid::new_v4();

        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();

        for i in 0..10 {
            let sample = TelemetrySample {
                timestamp: now + i as u64,
                worker_id: Some(worker_id),
                rss_mib: 100.0 + i as f64,
                pss_mib: 80.0,
                private_dirty_mib: 0.0,
                anon_mib: 0.0,
                file_mib: 0.0,
                heap_alloc_mib: 0.0,
                heap_live_mib: 0.0,
                gpu_alloc_mib: 0.0,
                fd_count: 0,
                thread_count: 0,
                cpu_percent: 0.0,
                fps: None,
                frame_time_p50_ms: None,
                frame_time_p99_ms: None,
                dropped_frames: 0,
                missed_vsync: 0,
                jank_duration_ms: 0,
            };
            telemetry.record_sample(sample);
        }

        let avg = telemetry.avg_rss_window(3600).unwrap();
        assert!(avg > 100.0);
        assert!(avg < 110.0);
    }

    #[test]
    fn avg_fps() {
        let mut telemetry = TelemetryCore::new();
        let worker_id = uuid::Uuid::new_v4();

        for fps in [60.0, 55.0, 58.0, 62.0] {
            let sample = TelemetrySample {
                timestamp: 1000,
                worker_id: Some(worker_id),
                rss_mib: 100.0,
                pss_mib: 80.0,
                private_dirty_mib: 0.0,
                anon_mib: 0.0,
                file_mib: 0.0,
                heap_alloc_mib: 0.0,
                heap_live_mib: 0.0,
                gpu_alloc_mib: 0.0,
                fd_count: 0,
                thread_count: 0,
                cpu_percent: 0.0,
                fps: Some(fps),
                frame_time_p50_ms: None,
                frame_time_p99_ms: None,
                dropped_frames: 0,
                missed_vsync: 0,
                jank_duration_ms: 0,
            };
            telemetry.record_sample(sample);
        }

        let avg = telemetry.avg_fps().unwrap();
        assert!((avg - 58.75).abs() < 0.01);
    }
}
