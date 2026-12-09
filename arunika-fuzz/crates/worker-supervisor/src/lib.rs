//! Worker Supervisor - Pengelola eksekusi worker fuzzing dengan isolasi.
//!
//! Setiap worker berjalan dengan identitas workload dan konfigurasi yang jelas.
//! Worker yang crash tidak boleh menghentikan seluruh kampanye.

use arunika_fuzz_corpus_store::SeedEntry;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use thiserror::Error;
use uuid::Uuid;

/// Kesalahan supervisor worker.
#[derive(Debug, Error)]
pub enum SupervisorError {
    #[error("worker tidak tersedia: {0}")]
    WorkerUnavailable(String),
    #[error("eksekusi gagal: {0}")]
    ExecutionError(String),
    #[error("worker crash: {0}")]
    WorkerCrash(String),
    #[error("timeout eksekusi")]
    Timeout,
    #[error("resource melebihi batas: {0}")]
    ResourceLimitExceeded(String),
}

/// Identitas worker.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct WorkerId(pub Uuid);

/// Konfigurasi worker.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkerConfig {
    pub id: WorkerId,
    pub target: String, // mis. "dex-engine", "framework-api", "native-bridge"
    pub max_memory_mib: u64,
    pub max_cpu_percent: f64,
    pub max_exec_time_secs: u64,
    pub isolation_level: IsolationLevel,
    pub environment: String,
}

/// Tingkat isolasi worker.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum IsolationLevel {
    /// Proses terpisah (default).
    Process,
    /// Sandbox seccomp.
    Seccomp,
    /// Namespace isolasi penuh.
    Namespace,
    /// Tidak ada isolasi (hanya untuk pengembangan).
    None,
}

/// Status worker.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WorkerStatus {
    Idle,
    Running,
    Crashed,
    Stopped,
    Timeout,
}

/// Hasil eksekusi satu siklus.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CycleResult {
    pub cycle: u64,
    pub worker_id: WorkerId,
    pub duration_ms: u64,
    pub rss_mib: f64,
    pub pss_mib: f64,
    pub fd_count: u64,
    pub thread_count: u64,
    pub cpu_percent: f64,
    pub new_coverage: bool,
    pub anomalies: Vec<AnomalySignal>,
    pub crash_info: Option<CrashInfo>,
}

/// Informasi crash.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CrashInfo {
    pub crash_type: String,
    pub message: String,
    pub stack_trace: Option<String>,
    pub register_state: Option<String>,
}

/// Sinyal anomali dari eksekusi.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum AnomalySignal {
    MemoryGrowth { mib_per_1000_cycles: f64 },
    FpsRegression { fps_drop_percent: f64 },
    CpuSpin { percent: f64 },
    ResourceLeak { resource_type: String, delta: i64 },
    LatencySpike { latency_ms: u64, pct: u64 },
    Crash { crash_type: String, message: String },
}

/// Supervisor untuk mengelola worker.
pub struct WorkerSupervisor {
    workers: HashMap<WorkerId, WorkerInfo>,
    next_id: u64,
    global_stats: GlobalStats,
}

/// Informasi worker internal.
#[derive(Debug, Clone)]
pub struct WorkerInfo {
    #[allow(dead_code)]
    id: WorkerId,
    config: WorkerConfig,
    status: WorkerStatus,
    cycles_executed: u64,
    total_duration_ms: u64,
    crashes: u64,
    #[allow(dead_code)]
    timeouts: u64,
    #[allow(dead_code)]
    resource_violations: u64,
}

/// Statistik global supervisor.
#[derive(Debug, Clone, Default)]
pub struct GlobalStats {
    total_cycles: u64,
    total_crashes: u64,
    #[allow(dead_code)]
    total_timeouts: u64,
    #[allow(dead_code)]
    total_resource_violations: u64,
    workers_created: u64,
    workers_stopped: u64,
}

impl WorkerSupervisor {
    /// Buat supervisor baru.
    pub fn new() -> Self {
        Self {
            workers: HashMap::new(),
            next_id: 0,
            global_stats: GlobalStats::default(),
        }
    }

    /// Buat worker baru dengan konfigurasi.
    pub fn spawn_worker(&mut self, target: String, isolation_level: IsolationLevel) -> WorkerId {
        let id = WorkerId(Uuid::new_v4());
        let config = WorkerConfig {
            id,
            target,
            max_memory_mib: 4096,
            max_cpu_percent: 100.0,
            max_exec_time_secs: 300,
            isolation_level,
            environment: "linux-x86_64".to_string(),
        };

        let info = WorkerInfo {
            id,
            config: config.clone(),
            status: WorkerStatus::Idle,
            cycles_executed: 0,
            total_duration_ms: 0,
            crashes: 0,
            timeouts: 0,
            resource_violations: 0,
        };

        self.workers.insert(id, info);
        self.next_id += 1;
        self.global_stats.workers_created += 1;

        id
    }

    /// Eksekusi satu siklus pada worker.
    pub fn execute_cycle(
        &mut self,
        target: &str,
        seed: &SeedEntry,
        cycle: u64,
    ) -> Result<CycleResult, SupervisorError> {
        // Cari worker yang tersedia untuk target ini
        let worker_id = self.find_available_worker(target)?;

        // Simulasi eksekusi (dalam implementasi nyata, ini akan
        // memanggil target binary terisolasi)
        let result = self.execute_cycle_simulated(worker_id, seed, cycle)?;

        // Update statistik worker
        if let Some(info) = self.workers.get_mut(&worker_id) {
            info.cycles_executed += 1;
            info.total_duration_ms += result.duration_ms;
            info.status = WorkerStatus::Idle;

            if result.crash_info.is_some() {
                info.crashes += 1;
                self.global_stats.total_crashes += 1;
            }
        }

        self.global_stats.total_cycles += 1;

        Ok(result)
    }

    /// Cari worker yang tersedia untuk target.
    fn find_available_worker(&self, target: &str) -> Result<WorkerId, SupervisorError> {
        self.workers
            .iter()
            .find(|(_, info)| info.config.target == target && info.status == WorkerStatus::Idle)
            .map(|(id, _)| *id)
            .ok_or_else(|| SupervisorError::WorkerUnavailable(target.to_string()))
    }

    /// Simulasi eksekusi siklus (placeholder untuk integrasi nyata).
    fn execute_cycle_simulated(
        &mut self,
        worker_id: WorkerId,
        seed: &SeedEntry,
        cycle: u64,
    ) -> Result<CycleResult, SupervisorError> {
        // Simulasi waktu eksekusi
        let duration_ms = 50 + (cycle % 100);

        // Simulasi penggunaan memori
        let base_rss = 150.0;
        let rss_mib = base_rss + (cycle as f64 * 0.1) + (seed.size as f64 * 0.001);

        // Simulasi FD dan thread
        let fd_count = 10 + (cycle % 50);
        let thread_count = 5 + (cycle % 20);

        // Simulasi CPU
        let cpu_percent = 10.0 + (cycle as f64 % 50.0);

        // Simulasi coverage baru (menurun seiring waktu)
        let new_coverage = cycle < 100;

        // Simulasi anomali (jarang terjadi)
        let mut anomalies = Vec::new();
        if cycle.is_multiple_of(500) && cycle > 0 {
            anomalies.push(AnomalySignal::MemoryGrowth {
                mib_per_1000_cycles: 5.0,
            });
        }

        // Simulasi crash (sangat jarang)
        let crash_info = if cycle.is_multiple_of(10000) && cycle > 0 {
            Some(CrashInfo {
                crash_type: "NullPointerException".to_string(),
                message: "null pointer dereference in native code".to_string(),
                stack_trace: Some("at com.example.app.NativeMethod(Native Method)".to_string()),
                register_state: None,
            })
        } else {
            None
        };

        Ok(CycleResult {
            cycle,
            worker_id,
            duration_ms,
            rss_mib,
            pss_mib: rss_mib * 0.8,
            fd_count,
            thread_count,
            cpu_percent,
            new_coverage,
            anomalies,
            crash_info,
        })
    }

    /// Hentikan worker.
    pub fn stop_worker(&mut self, worker_id: WorkerId) -> Result<(), SupervisorError> {
        if let Some(info) = self.workers.get_mut(&worker_id) {
            info.status = WorkerStatus::Stopped;
            self.global_stats.workers_stopped += 1;
            Ok(())
        } else {
            Err(SupervisorError::WorkerUnavailable(format!(
                "{:?}",
                worker_id
            )))
        }
    }

    /// Dapatkan statistik supervisor.
    pub fn stats(&self) -> &GlobalStats {
        &self.global_stats
    }

    /// Dapatkan semua worker.
    pub fn workers(&self) -> Vec<&WorkerInfo> {
        self.workers.values().collect()
    }

    /// Dapatkan worker berdasarkan ID.
    pub fn worker(&self, id: WorkerId) -> Option<&WorkerInfo> {
        self.workers.get(&id)
    }
}

impl Default for WorkerSupervisor {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use tempfile::NamedTempFile;

    #[test]
    fn spawn_and_execute() {
        let mut supervisor = WorkerSupervisor::new();
        let worker_id = supervisor.spawn_worker("dex-engine".to_string(), IsolationLevel::Process);

        let mut file = NamedTempFile::new().unwrap();
        file.write_all(b"test seed").unwrap();

        let seed = arunika_fuzz_corpus_store::SeedEntry {
            hash: "test-hash".to_string(),
            path: file.path().to_path_buf(),
            size: 10,
            seed_type: arunika_fuzz_corpus_store::SeedType::Dex,
            mutations: Vec::new(),
            added_at: 0,
            usage_count: 0,
            findings: Vec::new(),
        };

        let result = supervisor.execute_cycle("dex-engine", &seed, 0).unwrap();
        assert_eq!(result.worker_id, worker_id);
        assert_eq!(result.cycle, 0);
        assert!(result.duration_ms > 0);
    }

    #[test]
    fn worker_crash_tracking() {
        let mut supervisor = WorkerSupervisor::new();
        let _worker_id =
            supervisor.spawn_worker("native-bridge".to_string(), IsolationLevel::Seccomp);

        // Simulasi beberapa siklus untuk memicu crash
        let mut file = NamedTempFile::new().unwrap();
        file.write_all(b"crash seed").unwrap();

        let seed = arunika_fuzz_corpus_store::SeedEntry {
            hash: "crash-hash".to_string(),
            path: file.path().to_path_buf(),
            size: 10,
            seed_type: arunika_fuzz_corpus_store::SeedType::JniBoundary,
            mutations: Vec::new(),
            added_at: 0,
            usage_count: 0,
            findings: Vec::new(),
        };

        // Jalankan 10001 siklus untuk memicu crash (setiap 10000)
        for i in 0..10001 {
            let result = supervisor.execute_cycle("native-bridge", &seed, i).unwrap();
            if let Some(info) = &result.crash_info {
                assert_eq!(info.crash_type, "NullPointerException");
                break;
            }
        }

        let stats = supervisor.stats();
        assert!(stats.total_crashes > 0);
    }

    #[test]
    fn worker_stop() {
        let mut supervisor = WorkerSupervisor::new();
        let worker_id = supervisor.spawn_worker("framework-api".to_string(), IsolationLevel::None);

        supervisor.stop_worker(worker_id).unwrap();
        let worker = supervisor.worker(worker_id).unwrap();
        assert_eq!(worker.status, WorkerStatus::Stopped);
    }
}
