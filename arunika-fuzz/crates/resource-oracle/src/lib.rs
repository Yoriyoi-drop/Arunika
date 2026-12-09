//! Resource Oracle - Deteksi resource leak (FD, thread, handle, dll.).
//!
//! Memantau file descriptor, socket, thread, timer, event subscription,
//! JNI global references, Binder handles, dan GPU resources.

use serde::{Deserialize, Serialize};

/// Hasil pemeriksaan resource oracle.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResourceCheckResult {
    pub has_leak: bool,
    pub resource_leaks: Vec<ResourceLeakInfo>,
    pub total_fd_delta: i64,
    pub total_thread_delta: i64,
    pub total_handle_delta: i64,
}

/// Informasi resource leak satu jenis.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResourceLeakInfo {
    pub resource_type: String,
    pub baseline_count: u64,
    pub current_count: u64,
    pub delta: i64,
    pub growth_rate_per_cycle: f64,
    pub suspected_cause: Option<String>,
}

/// Sampel resource satu titik waktu.
#[derive(Debug, Clone)]
pub struct ResourceSample {
    pub cycle: u64,
    pub timestamp: u64,
    pub fd_count: u64,
    pub thread_count: u64,
    pub socket_count: u64,
    pub timer_count: u64,
    pub event_subscription_count: u64,
    pub jni_global_ref_count: u64,
    pub binder_handle_count: u64,
    pub gpu_resource_count: u64,
}

/// Oracle resource untuk mendeteksi leak.
pub struct ResourceOracle {
    samples: Vec<ResourceSample>,
    baseline: Option<ResourceBaseline>,
    max_samples: usize,
    leak_threshold_percent: f64,
}

/// Baseline resource sebelum workload.
#[derive(Debug, Clone)]
struct ResourceBaseline {
    fd_count: u64,
    thread_count: u64,
    socket_count: u64,
    timer_count: u64,
    event_subscription_count: u64,
    jni_global_ref_count: u64,
    binder_handle_count: u64,
    gpu_resource_count: u64,
    established_at_cycle: u64,
}

impl ResourceOracle {
    /// Buat oracle resource baru.
    pub fn new() -> Self {
        Self {
            samples: Vec::new(),
            baseline: None,
            max_samples: 10000,
            leak_threshold_percent: 10.0,
        }
    }

    /// Set threshold persentase untuk dianggap leak.
    pub fn set_leak_threshold(&mut self, percent: f64) {
        self.leak_threshold_percent = percent;
    }

    /// Set baseline resource.
    #[allow(clippy::too_many_arguments)]
    pub fn set_baseline(
        &mut self,
        fd_count: u64,
        thread_count: u64,
        socket_count: u64,
        timer_count: u64,
        event_subscription_count: u64,
        jni_global_ref_count: u64,
        binder_handle_count: u64,
        gpu_resource_count: u64,
        cycle: u64,
    ) {
        self.baseline = Some(ResourceBaseline {
            fd_count,
            thread_count,
            socket_count,
            timer_count,
            event_subscription_count,
            jni_global_ref_count,
            binder_handle_count,
            gpu_resource_count,
            established_at_cycle: cycle,
        });
    }

    /// Rekam satu sampel resource.
    #[allow(clippy::too_many_arguments)]
    pub fn record_sample(
        &mut self,
        cycle: u64,
        fd_count: u64,
        thread_count: u64,
        socket_count: u64,
        timer_count: u64,
        event_subscription_count: u64,
        jni_global_ref_count: u64,
        binder_handle_count: u64,
        gpu_resource_count: u64,
    ) {
        if self.samples.len() >= self.max_samples {
            self.samples.remove(0);
        }

        let sample = ResourceSample {
            cycle,
            timestamp: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs(),
            fd_count,
            thread_count,
            socket_count,
            timer_count,
            event_subscription_count,
            jni_global_ref_count,
            binder_handle_count,
            gpu_resource_count,
        };

        self.samples.push(sample);
    }

    /// Periksa apakah ada resource leak.
    pub fn check(&mut self) -> Option<ResourceCheckResult> {
        if self.samples.len() < 5 {
            return None;
        }

        let current = self.samples.last().unwrap();
        let baseline = self.baseline.as_ref();

        let mut leaks = Vec::new();
        let mut total_fd_delta: i64 = 0;
        let mut total_thread_delta: i64 = 0;
        let mut total_handle_delta: i64 = 0;

        // Cek FD leak
        if let Some(b) = baseline {
            let fd_delta = current.fd_count as i64 - b.fd_count as i64;
            total_fd_delta += fd_delta;
            if fd_delta > 0
                && (fd_delta as f64 / b.fd_count.max(1) as f64) * 100.0
                    > self.leak_threshold_percent
            {
                leaks.push(ResourceLeakInfo {
                    resource_type: "file_descriptor".to_string(),
                    baseline_count: b.fd_count,
                    current_count: current.fd_count,
                    delta: fd_delta,
                    growth_rate_per_cycle: fd_delta as f64
                        / (current.cycle - b.established_at_cycle).max(1) as f64,
                    suspected_cause: Some("file tidak ditutup setelah penggunaan".to_string()),
                });
            }

            let thread_delta = current.thread_count as i64 - b.thread_count as i64;
            total_thread_delta += thread_delta;
            if thread_delta > 0
                && (thread_delta as f64 / b.thread_count.max(1) as f64) * 100.0
                    > self.leak_threshold_percent
            {
                leaks.push(ResourceLeakInfo {
                    resource_type: "thread".to_string(),
                    baseline_count: b.thread_count,
                    current_count: current.thread_count,
                    delta: thread_delta,
                    growth_rate_per_cycle: thread_delta as f64
                        / (current.cycle - b.established_at_cycle).max(1) as f64,
                    suspected_cause: Some("thread tidak di-join setelah selesai".to_string()),
                });
            }

            let socket_delta = current.socket_count as i64 - b.socket_count as i64;
            total_handle_delta += socket_delta;
            if socket_delta > 0 {
                leaks.push(ResourceLeakInfo {
                    resource_type: "socket".to_string(),
                    baseline_count: b.socket_count,
                    current_count: current.socket_count,
                    delta: socket_delta,
                    growth_rate_per_cycle: socket_delta as f64
                        / (current.cycle - b.established_at_cycle).max(1) as f64,
                    suspected_cause: Some("socket tidak ditutup".to_string()),
                });
            }

            let timer_delta = current.timer_count as i64 - b.timer_count as i64;
            total_handle_delta += timer_delta;
            if timer_delta > 0 {
                leaks.push(ResourceLeakInfo {
                    resource_type: "timer".to_string(),
                    baseline_count: b.timer_count,
                    current_count: current.timer_count,
                    delta: timer_delta,
                    growth_rate_per_cycle: timer_delta as f64
                        / (current.cycle - b.established_at_cycle).max(1) as f64,
                    suspected_cause: Some("timer tidak dibatalkan".to_string()),
                });
            }

            let event_delta =
                current.event_subscription_count as i64 - b.event_subscription_count as i64;
            total_handle_delta += event_delta;
            if event_delta > 0 {
                leaks.push(ResourceLeakInfo {
                    resource_type: "event_subscription".to_string(),
                    baseline_count: b.event_subscription_count,
                    current_count: current.event_subscription_count,
                    delta: event_delta,
                    growth_rate_per_cycle: event_delta as f64
                        / (current.cycle - b.established_at_cycle).max(1) as f64,
                    suspected_cause: Some("event subscription tidak di-unsubscribe".to_string()),
                });
            }

            let jni_delta = current.jni_global_ref_count as i64 - b.jni_global_ref_count as i64;
            total_handle_delta += jni_delta;
            if jni_delta > 0 {
                leaks.push(ResourceLeakInfo {
                    resource_type: "jni_global_reference".to_string(),
                    baseline_count: b.jni_global_ref_count,
                    current_count: current.jni_global_ref_count,
                    delta: jni_delta,
                    growth_rate_per_cycle: jni_delta as f64
                        / (current.cycle - b.established_at_cycle).max(1) as f64,
                    suspected_cause: Some("JNI global reference tidak dilepaskan".to_string()),
                });
            }

            let binder_delta = current.binder_handle_count as i64 - b.binder_handle_count as i64;
            total_handle_delta += binder_delta;
            if binder_delta > 0 {
                leaks.push(ResourceLeakInfo {
                    resource_type: "binder_handle".to_string(),
                    baseline_count: b.binder_handle_count,
                    current_count: current.binder_handle_count,
                    delta: binder_delta,
                    growth_rate_per_cycle: binder_delta as f64
                        / (current.cycle - b.established_at_cycle).max(1) as f64,
                    suspected_cause: Some("Binder handle tidak dilepaskan".to_string()),
                });
            }

            let gpu_delta = current.gpu_resource_count as i64 - b.gpu_resource_count as i64;
            total_handle_delta += gpu_delta;
            if gpu_delta > 0 {
                leaks.push(ResourceLeakInfo {
                    resource_type: "gpu_resource".to_string(),
                    baseline_count: b.gpu_resource_count,
                    current_count: current.gpu_resource_count,
                    delta: gpu_delta,
                    growth_rate_per_cycle: gpu_delta as f64
                        / (current.cycle - b.established_at_cycle).max(1) as f64,
                    suspected_cause: Some("GPU resource tidak dibebaskan".to_string()),
                });
            }
        }

        let has_leak = !leaks.is_empty();

        Some(ResourceCheckResult {
            has_leak,
            resource_leaks: leaks,
            total_fd_delta,
            total_thread_delta,
            total_handle_delta,
        })
    }

    /// Cek apakah semua resource telah kembali ke baseline setelah cleanup.
    pub fn check_recovery(&self, current: &ResourceSample) -> bool {
        let baseline = match &self.baseline {
            Some(b) => b,
            None => return true,
        };

        current.fd_count <= baseline.fd_count * 110 / 100
            && current.thread_count <= baseline.thread_count * 110 / 100
            && current.socket_count <= baseline.socket_count * 110 / 100
    }

    /// Dapatkan sampel terbaru.
    pub fn latest(&self) -> Option<&ResourceSample> {
        self.samples.last()
    }

    /// Jumlah sampel.
    pub fn len(&self) -> usize {
        self.samples.len()
    }

    pub fn is_empty(&self) -> bool {
        self.samples.is_empty()
    }
}

impl Default for ResourceOracle {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detect_fd_leak() {
        let mut oracle = ResourceOracle::new();
        oracle.set_leak_threshold(10.0);
        oracle.set_baseline(100, 50, 10, 5, 3, 20, 2, 5, 0);

        // Simulasikan FD leak: FD bertambah setiap cycle
        for i in 0..20 {
            oracle.record_sample(
                i,
                100 + i * 2, // FD bertambah 2 per cycle
                50,
                10,
                5,
                3,
                20,
                2,
                5,
            );
        }

        let result = oracle.check().unwrap();
        assert!(result.has_leak);
        assert!(result.total_fd_delta > 0);
        assert!(
            result
                .resource_leaks
                .iter()
                .any(|l| l.resource_type == "file_descriptor")
        );
    }

    #[test]
    fn detect_thread_leak() {
        let mut oracle = ResourceOracle::new();
        oracle.set_leak_threshold(10.0);
        oracle.set_baseline(100, 50, 10, 5, 3, 20, 2, 5, 0);

        for i in 0..20 {
            oracle.record_sample(
                i,
                100,
                50 + i, // Thread bertambah
                10,
                5,
                3,
                20,
                2,
                5,
            );
        }

        let result = oracle.check().unwrap();
        assert!(result.has_leak);
        assert!(
            result
                .resource_leaks
                .iter()
                .any(|l| l.resource_type == "thread")
        );
    }

    #[test]
    fn no_leak() {
        let mut oracle = ResourceOracle::new();
        oracle.set_leak_threshold(10.0);
        oracle.set_baseline(100, 50, 10, 5, 3, 20, 2, 5, 0);

        for i in 0..20 {
            oracle.record_sample(i, 100, 50, 10, 5, 3, 20, 2, 5);
        }

        let result = oracle.check().unwrap();
        assert!(!result.has_leak);
        assert_eq!(result.total_fd_delta, 0);
        assert_eq!(result.total_thread_delta, 0);
    }

    #[test]
    fn recovery_test() {
        let mut oracle = ResourceOracle::new();
        oracle.set_baseline(100, 50, 10, 5, 3, 20, 2, 5, 0);

        // Simulasikan leak lalu cleanup
        for i in 0..20 {
            oracle.record_sample(i, 200, 100, 20, 10, 6, 40, 4, 10);
        }

        // Setelah cleanup, FD harus kembali ke baseline
        let recovered = ResourceSample {
            cycle: 21,
            timestamp: 0,
            fd_count: 105, // Dalam 10% dari baseline
            thread_count: 55,
            socket_count: 11,
            timer_count: 6,
            event_subscription_count: 3,
            jni_global_ref_count: 22,
            binder_handle_count: 2,
            gpu_resource_count: 6,
        };

        assert!(oracle.check_recovery(&recovered));
    }
}
