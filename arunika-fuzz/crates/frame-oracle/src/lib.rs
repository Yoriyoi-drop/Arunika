//! Frame Oracle - Deteksi FPS drop dan frame-time regression.
//!
//! Merekam frame-time p50/p95/p99, missed vsync, dropped frames,
//! jank duration, waktu render, dan present time.

use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

/// Hasil pemeriksaan frame oracle.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FrameCheckResult {
    pub has_regression: bool,
    pub current_fps: f64,
    pub baseline_fps: f64,
    pub fps_drop_percent: f64,
    pub frame_time_p50_ms: f64,
    pub frame_time_p95_ms: f64,
    pub frame_time_p99_ms: f64,
    pub missed_vsync_count: u64,
    pub dropped_frames: u64,
    pub jank_duration_ms: u64,
    pub render_time_ms: f64,
    pub present_time_ms: f64,
    pub input_to_present_latency_ms: Option<f64>,
}

/// Sampel frame time satu frame.
#[derive(Debug, Clone)]
pub struct FrameSample {
    pub frame_index: u64,
    pub timestamp_ms: f64,
    pub frame_time_ms: f64,
    pub render_time_ms: f64,
    pub present_time_ms: f64,
    pub missed_vsync: bool,
    pub dropped: bool,
    pub input_event_time_ms: Option<f64>,
}

/// Oracle frame untuk deteksi regresi performa rendering.
pub struct FrameOracle {
    samples: VecDeque<FrameSample>,
    baseline_fps: Option<f64>,
    max_samples: usize,
    fps_threshold_percent: f64,
    frame_time_threshold_ms: f64,
    target_refresh_rate_hz: f64,
}

impl FrameOracle {
    /// Buat oracle frame baru.
    pub fn new() -> Self {
        Self {
            samples: VecDeque::new(),
            baseline_fps: None,
            max_samples: 10000,
            fps_threshold_percent: 10.0,    // 10% drop dianggap regresi
            frame_time_threshold_ms: 16.67, // 60 FPS threshold
            target_refresh_rate_hz: 60.0,
        }
    }

    /// Set target refresh rate (mis. 60, 90, 120 Hz).
    pub fn set_refresh_rate(&mut self, hz: f64) {
        self.target_refresh_rate_hz = hz;
        self.frame_time_threshold_ms = 1000.0 / hz;
    }

    /// Set threshold persentase drop FPS untuk dianggap regresi.
    pub fn set_fps_threshold(&mut self, percent: f64) {
        self.fps_threshold_percent = percent;
    }

    /// Set baseline FPS untuk perbandingan.
    pub fn set_baseline_fps(&mut self, fps: f64) {
        self.baseline_fps = Some(fps);
    }

    /// Rekam satu frame sample.
    pub fn record_frame(&mut self, sample: FrameSample) {
        if self.samples.len() >= self.max_samples {
            self.samples.pop_front();
        }
        self.samples.push_back(sample);
    }

    /// Rekam banyak frame sekaligus.
    pub fn record_frames(&mut self, samples: Vec<FrameSample>) {
        for sample in samples {
            self.record_frame(sample);
        }
    }

    /// Periksa apakah ada regresi FPS.
    pub fn check(&mut self) -> Option<FrameCheckResult> {
        if self.samples.len() < 10 {
            return None;
        }

        let current_fps = self.calculate_current_fps();
        let baseline_fps = self.baseline_fps.unwrap_or(current_fps);

        let fps_drop_percent = if baseline_fps > 0.0 {
            (baseline_fps - current_fps) / baseline_fps * 100.0
        } else {
            0.0
        };

        let frame_times: Vec<f64> = self.samples.iter().map(|s| s.frame_time_ms).collect();
        let frame_time_p50 = percentile(&frame_times, 50.0);
        let frame_time_p95 = percentile(&frame_times, 95.0);
        let frame_time_p99 = percentile(&frame_times, 99.0);

        let missed_vsync_count: u64 = self.samples.iter().filter(|s| s.missed_vsync).count() as u64;
        let dropped_frames: u64 = self.samples.iter().filter(|s| s.dropped).count() as u64;
        let jank_duration_ms: u64 = self
            .samples
            .iter()
            .filter(|s| s.frame_time_ms > self.frame_time_threshold_ms)
            .map(|s| (s.frame_time_ms - self.frame_time_threshold_ms) as u64)
            .sum();

        let render_time_ms: f64 =
            self.samples.iter().map(|s| s.render_time_ms).sum::<f64>() / self.samples.len() as f64;

        let present_time_ms: f64 =
            self.samples.iter().map(|s| s.present_time_ms).sum::<f64>() / self.samples.len() as f64;

        let input_to_present_latency_ms = self
            .samples
            .iter()
            .filter_map(|s| s.input_event_time_ms.map(|t| s.timestamp_ms - t))
            .collect::<Vec<f64>>()
            .average();

        let has_regression = fps_drop_percent > self.fps_threshold_percent
            || frame_time_p99 > self.frame_time_threshold_ms * 2.0
            || dropped_frames > self.samples.len() as u64 / 10;

        Some(FrameCheckResult {
            has_regression,
            current_fps,
            baseline_fps,
            fps_drop_percent,
            frame_time_p50_ms: frame_time_p50,
            frame_time_p95_ms: frame_time_p95,
            frame_time_p99_ms: frame_time_p99,
            missed_vsync_count,
            dropped_frames,
            jank_duration_ms,
            render_time_ms,
            present_time_ms,
            input_to_present_latency_ms,
        })
    }

    /// Hitung FPS saat ini berdasarkan window terdekat.
    fn calculate_current_fps(&self) -> f64 {
        if self.samples.is_empty() {
            return 0.0;
        }

        let first = self.samples.front().unwrap();
        let last = self.samples.back().unwrap();
        let duration_ms = last.timestamp_ms - first.timestamp_ms;

        if duration_ms <= 0.0 {
            return 0.0;
        }

        (self.samples.len() as f64 / duration_ms) * 1000.0
    }

    /// Cek apakah FPS telah pulih setelah workload berakhir.
    pub fn fps_recovered(&self, current_fps: f64, tolerance_percent: f64) -> bool {
        let baseline = self.baseline_fps.unwrap_or(current_fps);
        let threshold = baseline * (1.0 - tolerance_percent / 100.0);
        current_fps >= threshold
    }

    /// Dapatkan sampel frame terbaru.
    pub fn recent_samples(&self, count: usize) -> Vec<&FrameSample> {
        self.samples.iter().rev().take(count).collect()
    }

    /// Jumlah sampel.
    pub fn len(&self) -> usize {
        self.samples.len()
    }

    pub fn is_empty(&self) -> bool {
        self.samples.is_empty()
    }
}

/// Hitung persentil dari data yang sudah diurutkan.
fn percentile(data: &[f64], p: f64) -> f64 {
    if data.is_empty() {
        return 0.0;
    }

    let mut sorted: Vec<f64> = data.to_vec();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap());

    let len = sorted.len();
    if len == 0 {
        return 0.0;
    }
    let index = ((p / 100.0) * (len as f64 - 1.0)) as usize;
    sorted[index.min(len - 1)]
}

/// Trait untuk menghitung rata-rata.
trait Average {
    fn average(&self) -> Option<f64>;
}

impl Average for Vec<f64> {
    fn average(&self) -> Option<f64> {
        if self.is_empty() {
            return None;
        }
        Some(self.iter().sum::<f64>() / self.len() as f64)
    }
}

impl Average for &[f64] {
    fn average(&self) -> Option<f64> {
        if self.is_empty() {
            return None;
        }
        Some(self.iter().sum::<f64>() / self.len() as f64)
    }
}

impl Default for FrameOracle {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detect_fps_regression() {
        let mut oracle = FrameOracle::new();
        oracle.set_refresh_rate(60.0);
        oracle.set_fps_threshold(10.0);
        oracle.set_baseline_fps(60.0);

        // Simulasikan 60 FPS baseline
        for i in 0..20 {
            oracle.record_frame(FrameSample {
                frame_index: i,
                timestamp_ms: i as f64 * (1000.0 / 60.0 * 20.0 / 19.0),
                frame_time_ms: 16.67,
                render_time_ms: 10.0,
                present_time_ms: 2.0,
                missed_vsync: false,
                dropped: false,
                input_event_time_ms: Some(i as f64 * 16.67 - 5.0),
            });
        }

        let result = oracle.check().unwrap();
        assert!(!result.has_regression);
        assert!((result.current_fps - 60.0).abs() < 1.0);
    }

    #[test]
    fn detect_fps_drop() {
        let mut oracle = FrameOracle::new();
        oracle.set_refresh_rate(60.0);
        oracle.set_fps_threshold(10.0);
        oracle.set_baseline_fps(60.0);

        // Simulasikan FPS drop ke 30 FPS
        for i in 0..20 {
            oracle.record_frame(FrameSample {
                frame_index: i,
                timestamp_ms: i as f64 * 33.33,
                frame_time_ms: 33.33,
                render_time_ms: 25.0,
                present_time_ms: 4.0,
                missed_vsync: true,
                dropped: true,
                input_event_time_ms: Some(i as f64 * 33.33 - 10.0),
            });
        }

        let result = oracle.check().unwrap();
        assert!(result.has_regression);
        assert!(result.fps_drop_percent > 10.0);
        assert!(result.dropped_frames > 0);
    }

    #[test]
    fn frame_time_percentiles() {
        let mut oracle = FrameOracle::new();

        for i in 0..100 {
            oracle.record_frame(FrameSample {
                frame_index: i,
                timestamp_ms: i as f64 * 16.67,
                frame_time_ms: 16.67 + (i as f64 % 10.0) * 2.0,
                render_time_ms: 10.0,
                present_time_ms: 2.0,
                missed_vsync: false,
                dropped: false,
                input_event_time_ms: None,
            });
        }

        let result = oracle.check().unwrap();
        assert!(result.frame_time_p50_ms > 16.0);
        assert!(result.frame_time_p99_ms > result.frame_time_p50_ms);
    }

    #[test]
    fn fps_recovery() {
        let mut oracle = FrameOracle::new();
        oracle.set_refresh_rate(60.0);
        oracle.set_baseline_fps(60.0);

        // FPS drop lalu pulih
        assert!(!oracle.fps_recovered(30.0, 10.0));
        assert!(oracle.fps_recovered(55.0, 10.0));
    }
}
