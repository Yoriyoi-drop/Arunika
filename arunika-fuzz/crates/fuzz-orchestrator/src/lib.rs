//! Fuzz Orchestrator - Otak utama sistem fuzzing Arunika.
//!
//! Mengelola kampanye fuzzing, jadwal pekerjaan, koordinator worker,
//! dan integrasi semua oracle dan analyser.
//!
//! Desain mengikuti prinsip: satu tanggung jawab per crate, dependensi
//! satu arah, dan tidak ada monolith.

use arunika_fuzz_anomaly_ranker::AnomalyRanker;
use arunika_fuzz_corpus_store::CorpusStore;
use arunika_fuzz_differential_oracle::DifferentialOracle;
use arunika_fuzz_frame_oracle::FrameOracle;
use arunika_fuzz_memory_oracle::MemoryOracle;
use arunika_fuzz_regression_db::{RegressionDb, StoredFinding};
use arunika_fuzz_resource_oracle::ResourceOracle;
use arunika_fuzz_telemetry_core::TelemetryCore;
use arunika_fuzz_testcase_minimizer::TestcaseMinimizer;
use arunika_fuzz_worker_supervisor::{AnomalySignal, CycleResult, WorkerSupervisor};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::SystemTime;
use thiserror::Error;
use uuid::Uuid;

/// Kesalahan orchestrator.
#[derive(Debug, Error)]
pub enum OrchestratorError {
    #[error("kampanye tidak ditemukan: {0}")]
    CampaignNotFound(String),
    #[error("worker tidak tersedia: {0}")]
    WorkerUnavailable(String),
    #[error("seed tidak valid: {0}")]
    InvalidSeed(String),
    #[error("konfigurasi tidak valid: {0}")]
    InvalidConfig(String),
    #[error("telemetry gagal: {0}")]
    TelemetryError(String),
    #[error("oracle gagal: {0}")]
    OracleError(String),
    #[error("I/O error: {0}")]
    IoError(String),
    #[error("supervisor error: {0}")]
    SupervisorError(String),
}

impl From<std::io::Error> for OrchestratorError {
    fn from(e: std::io::Error) -> Self {
        OrchestratorError::IoError(e.to_string())
    }
}

impl From<arunika_fuzz_worker_supervisor::SupervisorError> for OrchestratorError {
    fn from(e: arunika_fuzz_worker_supervisor::SupervisorError) -> Self {
        OrchestratorError::SupervisorError(e.to_string())
    }
}

impl From<arunika_fuzz_corpus_store::CorpusError> for OrchestratorError {
    fn from(e: arunika_fuzz_corpus_store::CorpusError) -> Self {
        OrchestratorError::IoError(e.to_string())
    }
}

impl From<arunika_fuzz_regression_db::RegressionDbError> for OrchestratorError {
    fn from(e: arunika_fuzz_regression_db::RegressionDbError) -> Self {
        OrchestratorError::IoError(e.to_string())
    }
}

/// Tingkat prioritas temuan.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum FindingPriority {
    P0 = 0,
    P1 = 1,
    P2 = 2,
    P3 = 3,
}

/// Status temuan sejalan dengan spesifikasi.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FindingStatus {
    Observed,
    Reproduced,
    Minimized,
    Attributed,
    Fixed,
    RegressionPassed,
}

/// Kampanye fuzzing: satu run terkoordinasi dengan budget waktu dan resource.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Campaign {
    pub id: Uuid,
    pub name: String,
    pub target: String,
    pub profile: BuildProfile,
    pub seed_corpus: Vec<PathBuf>,
    pub max_cycles: u64,
    pub warmup_cycles: u64,
    pub cleanup_wait_ms: u64,
    pub time_budget_secs: u64,
    pub memory_budget_mib: u64,
    pub created_at: SystemTime,
    pub status: CampaignStatus,
    pub findings: Vec<Uuid>,
}

/// Profil build yang diuji.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BuildProfile {
    Debug,
    Release,
    SanitizerAddress,
    SanitizerThread,
    SanitizerMemory,
}

/// ID temuan.
pub type FindingId = Uuid;

/// Status kampanye.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CampaignStatus {
    Queued,
    Running,
    Paused,
    Completed,
    Aborted,
}

/// Temuan terstruktur.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Finding {
    pub id: FindingId,
    pub category: String,
    pub severity: FindingPriority,
    pub target: String,
    pub platform: String,
    pub build_profile: BuildProfile,
    pub status: FindingStatus,
    pub workload: WorkloadInfo,
    pub measurements: MeasurementSnapshot,
    pub analysis: AnalysisInfo,
}

/// Informasi workload yang menghasilkan temuan.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkloadInfo {
    pub seed_hash: String,
    pub cycles: u64,
    pub warmup_cycles: u64,
    pub cleanup_wait_ms: u64,
    pub mutation_sequence: Vec<String>,
    pub build_config: String,
    pub environment: String,
}

/// Snapshot pengukuran saat temuan.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MeasurementSnapshot {
    pub rss_baseline_mib: f64,
    pub rss_final_mib: f64,
    pub pss_baseline_mib: f64,
    pub pss_final_mib: f64,
    pub fd_delta: i64,
    pub thread_delta: i64,
    pub cpu_percent: f64,
    pub fps_avg: Option<f64>,
    pub frame_time_p50_ms: Option<f64>,
    pub frame_time_p99_ms: Option<f64>,
}

/// Informasi analisis temuan.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AnalysisInfo {
    pub slope_mib_per_1000_cycles: Option<f64>,
    pub reproductions: u64,
    pub confidence: f64,
    pub attributed_cause: Option<String>,
}

/// Orchestrator utama.
pub struct Orchestrator {
    campaigns: HashMap<Uuid, Campaign>,
    corpus_store: CorpusStore,
    worker_supervisor: WorkerSupervisor,
    telemetry: TelemetryCore,
    memory_oracle: MemoryOracle,
    frame_oracle: FrameOracle,
    resource_oracle: ResourceOracle,
    differential_oracle: DifferentialOracle,
    anomaly_ranker: AnomalyRanker,
    #[allow(dead_code)]
    testcase_minimizer: TestcaseMinimizer,
    regression_db: RegressionDb,
}

impl Orchestrator {
    /// Buat orchestrator baru.
    pub fn new(corpus_dir: PathBuf, regression_dir: PathBuf) -> Result<Self, OrchestratorError> {
        Ok(Self {
            campaigns: HashMap::new(),
            corpus_store: CorpusStore::new(corpus_dir)?,
            worker_supervisor: WorkerSupervisor::new(),
            telemetry: TelemetryCore::new(),
            memory_oracle: MemoryOracle::new(),
            frame_oracle: FrameOracle::new(),
            resource_oracle: ResourceOracle::new(),
            differential_oracle: DifferentialOracle::new(),
            anomaly_ranker: AnomalyRanker::new(),
            testcase_minimizer: TestcaseMinimizer::new(),
            regression_db: RegressionDb::new(regression_dir)?,
        })
    }

    /// Buat kampanye baru.
    #[allow(clippy::too_many_arguments)]
    pub fn create_campaign(
        &mut self,
        name: String,
        target: String,
        profile: BuildProfile,
        max_cycles: u64,
        warmup_cycles: u64,
        cleanup_wait_ms: u64,
        time_budget_secs: u64,
        memory_budget_mib: u64,
    ) -> Uuid {
        let id = Uuid::new_v4();
        let campaign = Campaign {
            id,
            name,
            target,
            profile,
            seed_corpus: Vec::new(),
            max_cycles,
            warmup_cycles,
            cleanup_wait_ms,
            time_budget_secs,
            memory_budget_mib,
            created_at: SystemTime::now(),
            status: CampaignStatus::Queued,
            findings: Vec::new(),
        };
        self.campaigns.insert(id, campaign);
        id
    }

    /// Tambah seed corpus ke kampanye.
    pub fn add_seed(
        &mut self,
        campaign_id: Uuid,
        seed_path: PathBuf,
    ) -> Result<(), OrchestratorError> {
        let campaign = self
            .campaigns
            .get_mut(&campaign_id)
            .ok_or_else(|| OrchestratorError::CampaignNotFound(campaign_id.to_string()))?;
        self.corpus_store.register_seed(&seed_path)?;
        campaign.seed_corpus.push(seed_path);
        Ok(())
    }

    /// Jalankan kampanye.
    pub fn run_campaign(&mut self, campaign_id: Uuid) -> Result<Vec<Finding>, OrchestratorError> {
        let campaign = self
            .campaigns
            .get(&campaign_id)
            .ok_or_else(|| OrchestratorError::CampaignNotFound(campaign_id.to_string()))?
            .clone();

        let mut findings = Vec::new();
        let mut cycle: u64 = 0;
        let start_time = SystemTime::now();

        let seeds: Vec<_> = campaign
            .seed_corpus
            .iter()
            .filter_map(|p| self.corpus_store.load_seed(p))
            .collect();

        if seeds.is_empty() {
            return Err(OrchestratorError::InvalidSeed(
                "tidak ada seed yang dapat dimuat".to_string(),
            ));
        }

        // Fase warm-up
        for i in 0..campaign.warmup_cycles {
            let seed_idx = (i % seeds.len() as u64) as usize;
            let seed = &seeds[seed_idx];
            let result = self
                .worker_supervisor
                .execute_cycle(&campaign.target, seed, i)?;
            self.telemetry.record_cycle(&result);
            cycle = i + 1;
        }

        // Fase utama
        while cycle < campaign.max_cycles {
            let elapsed = start_time
                .elapsed()
                .map_err(|e| OrchestratorError::TelemetryError(e.to_string()))?;
            if elapsed.as_secs() >= campaign.time_budget_secs {
                break;
            }

            let seed_idx = (cycle % seeds.len() as u64) as usize;
            let seed = &seeds[seed_idx];
            let result = self
                .worker_supervisor
                .execute_cycle(&campaign.target, seed, cycle)?;

            let anomalies = self.run_oracles(&result, &campaign);
            let ranked = self.anomaly_ranker.rank(&anomalies);

            for ranked_anomaly in ranked {
                let anomaly = &ranked_anomaly.anomaly;
                let priority = match anomaly {
                    AnomalySignal::Crash { .. } => FindingPriority::P0,
                    AnomalySignal::MemoryGrowth { .. } | AnomalySignal::ResourceLeak { .. } => {
                        FindingPriority::P1
                    }
                    _ => FindingPriority::P2,
                };
                if priority <= FindingPriority::P1 {
                    let finding = self.create_finding(campaign_id, anomaly, &result, seed)?;
                    findings.push(finding.clone());
                    let sf: StoredFinding = (&finding).into();
                    let _id = self.regression_db.insert(sf);
                }
            }

            self.telemetry.record_cycle(&result);
            cycle += 1;
        }

        // Coba lakukan cleanup / presentasi frame terakhir
        let cleanup_result =
            self.worker_supervisor
                .execute_cycle(&campaign.target, &seeds[0], cycle)?;
        self.telemetry.record_cycle(&cleanup_result);

        if let Some(c) = self.campaigns.get_mut(&campaign_id) {
            c.status = CampaignStatus::Completed;
            c.findings = findings.iter().map(|f| f.id).collect();
        }

        Ok(findings)
    }

    /// Jalankan semua oracle terhadap hasil satu siklus eksekusi.
    fn run_oracles(&mut self, result: &CycleResult, _campaign: &Campaign) -> Vec<AnomalySignal> {
        let mut anomalies = Vec::new();

        if let Some(mem_result) = self.memory_oracle.check()
            && mem_result.has_anomaly
        {
            anomalies.push(AnomalySignal::MemoryGrowth {
                mib_per_1000_cycles: mem_result.slope_mib_per_1000_cycles,
            });
        }
        if let Some(frame_result) = self.frame_oracle.check()
            && frame_result.has_regression
        {
            anomalies.push(AnomalySignal::FpsRegression {
                fps_drop_percent: frame_result.fps_drop_percent,
            });
        }
        if let Some(resource_result) = self.resource_oracle.check()
            && resource_result.has_leak
        {
            for leak in resource_result.resource_leaks {
                anomalies.push(AnomalySignal::ResourceLeak {
                    resource_type: leak.resource_type,
                    delta: leak.delta,
                });
            }
        }
        if let Some(diff_result) = self.differential_oracle.check(result)
            && diff_result.has_regression
        {
            anomalies.push(AnomalySignal::CpuSpin {
                percent: diff_result.delta_percent,
            });
        }

        anomalies
    }

    /// Buat Finding dari hasil eksekusi siklus.
    fn create_finding(
        &mut self,
        campaign_id: Uuid,
        anomaly: &AnomalySignal,
        result: &CycleResult,
        seed: &arunika_fuzz_corpus_store::SeedEntry,
    ) -> Result<Finding, OrchestratorError> {
        let campaign = self
            .campaigns
            .get(&campaign_id)
            .ok_or_else(|| OrchestratorError::CampaignNotFound(campaign_id.to_string()))?;

        Ok(Finding {
            id: Uuid::new_v4(),
            category: match anomaly {
                AnomalySignal::MemoryGrowth { .. } => "rss_growth".to_string(),
                AnomalySignal::FpsRegression { .. } => "fps_regression".to_string(),
                AnomalySignal::CpuSpin { .. } => "cpu_spin".to_string(),
                AnomalySignal::ResourceLeak { .. } => "resource_leak".to_string(),
                AnomalySignal::LatencySpike { .. } => "latency_spike".to_string(),
                AnomalySignal::Crash { .. } => "crash".to_string(),
            },
            severity: match anomaly {
                AnomalySignal::Crash { .. } => FindingPriority::P0,
                AnomalySignal::MemoryGrowth { .. } | AnomalySignal::ResourceLeak { .. } => {
                    FindingPriority::P1
                }
                _ => FindingPriority::P2,
            },
            target: campaign.target.clone(),
            platform: "linux".to_string(),
            build_profile: campaign.profile,
            status: FindingStatus::Observed,
            workload: WorkloadInfo {
                seed_hash: seed.hash.clone(),
                cycles: result.cycle,
                warmup_cycles: campaign.warmup_cycles,
                cleanup_wait_ms: campaign.cleanup_wait_ms,
                mutation_sequence: seed.mutations.clone(),
                build_config: format!("{:?}", campaign.profile),
                environment: "linux-x86_64".to_string(),
            },
            measurements: MeasurementSnapshot {
                rss_baseline_mib: result.rss_mib,
                rss_final_mib: result.rss_mib,
                pss_baseline_mib: result.pss_mib,
                pss_final_mib: result.pss_mib,
                fd_delta: result.fd_count as i64,
                thread_delta: result.thread_count as i64,
                cpu_percent: result.cpu_percent,
                fps_avg: None,
                frame_time_p50_ms: None,
                frame_time_p99_ms: None,
            },
            analysis: AnalysisInfo {
                slope_mib_per_1000_cycles: match anomaly {
                    AnomalySignal::MemoryGrowth {
                        mib_per_1000_cycles,
                    } => Some(*mib_per_1000_cycles),
                    _ => None,
                },
                reproductions: 1,
                confidence: 0.5,
                attributed_cause: None,
            },
        })
    }

    /// Dapatkan semua temuan untuk suatu kampanye.
    pub fn campaign_findings(&self, campaign_id: Uuid) -> Vec<Finding> {
        self.campaigns
            .get(&campaign_id)
            .map(|c| {
                c.findings
                    .iter()
                    .filter_map(|id| self.regression_db.find(*id).map(|sf| sf.into()))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Dapatkan semua kampanye.
    pub fn campaigns(&self) -> Vec<&Campaign> {
        self.campaigns.values().collect()
    }
}

impl Default for Orchestrator {
    fn default() -> Self {
        Self::new(
            PathBuf::from("./campaigns/corpus"),
            PathBuf::from("./campaigns/regression"),
        )
        .expect("gagal membuat orchestrator default")
    }
}

/// Konversi StoredFinding dari regression-db ke Finding di orchestrator.
impl From<StoredFinding> for Finding {
    fn from(sf: StoredFinding) -> Self {
        Finding {
            id: sf.id,
            category: sf.category,
            severity: match sf.severity {
                arunika_fuzz_regression_db::FindingPriority::P0 => FindingPriority::P0,
                arunika_fuzz_regression_db::FindingPriority::P1 => FindingPriority::P1,
                arunika_fuzz_regression_db::FindingPriority::P2 => FindingPriority::P2,
                arunika_fuzz_regression_db::FindingPriority::P3 => FindingPriority::P3,
            },
            target: sf.target,
            platform: sf.platform,
            build_profile: match sf.build_profile.as_str() {
                "Debug" => BuildProfile::Debug,
                "Release" => BuildProfile::Release,
                "SanitizerAddress" => BuildProfile::SanitizerAddress,
                "SanitizerThread" => BuildProfile::SanitizerThread,
                "SanitizerMemory" => BuildProfile::SanitizerMemory,
                _ => BuildProfile::Debug,
            },
            status: match sf.status {
                arunika_fuzz_regression_db::FindingStatus::Observed => FindingStatus::Observed,
                arunika_fuzz_regression_db::FindingStatus::Reproduced => FindingStatus::Reproduced,
                arunika_fuzz_regression_db::FindingStatus::Minimized => FindingStatus::Minimized,
                arunika_fuzz_regression_db::FindingStatus::Attributed => FindingStatus::Attributed,
                arunika_fuzz_regression_db::FindingStatus::Fixed => FindingStatus::Fixed,
                arunika_fuzz_regression_db::FindingStatus::RegressionPassed => {
                    FindingStatus::RegressionPassed
                }
            },
            workload: WorkloadInfo {
                seed_hash: sf.workload_info.seed_hash,
                cycles: sf.workload_info.cycles,
                warmup_cycles: sf.workload_info.warmup_cycles,
                cleanup_wait_ms: sf.workload_info.cleanup_wait_ms,
                mutation_sequence: sf.workload_info.mutation_sequence.clone(),
                build_config: sf.workload_info.build_config,
                environment: sf.workload_info.environment,
            },
            measurements: MeasurementSnapshot {
                rss_baseline_mib: sf.measurement_snapshot.rss_baseline_mib,
                rss_final_mib: sf.measurement_snapshot.rss_final_mib,
                pss_baseline_mib: sf.measurement_snapshot.pss_baseline_mib,
                pss_final_mib: sf.measurement_snapshot.pss_final_mib,
                fd_delta: sf.measurement_snapshot.fd_delta,
                thread_delta: sf.measurement_snapshot.thread_delta,
                cpu_percent: sf.measurement_snapshot.cpu_percent,
                fps_avg: sf.measurement_snapshot.fps_avg,
                frame_time_p50_ms: sf.measurement_snapshot.frame_time_p50_ms,
                frame_time_p99_ms: sf.measurement_snapshot.frame_time_p99_ms,
            },
            analysis: AnalysisInfo {
                slope_mib_per_1000_cycles: sf.analysis_info.slope_mib_per_1000_cycles,
                reproductions: sf.analysis_info.reproductions,
                confidence: sf.analysis_info.confidence,
                attributed_cause: sf.analysis_info.attributed_cause.clone(),
            },
        }
    }
}

/// Konversi Finding dari orchestrator ke StoredFinding untuk regression-db.
impl From<&Finding> for StoredFinding {
    fn from(f: &Finding) -> Self {
        StoredFinding {
            id: f.id,
            category: f.category.clone(),
            severity: match f.severity {
                FindingPriority::P0 => arunika_fuzz_regression_db::FindingPriority::P0,
                FindingPriority::P1 => arunika_fuzz_regression_db::FindingPriority::P1,
                FindingPriority::P2 => arunika_fuzz_regression_db::FindingPriority::P2,
                FindingPriority::P3 => arunika_fuzz_regression_db::FindingPriority::P3,
            },
            target: f.target.clone(),
            platform: f.platform.clone(),
            build_profile: format!("{:?}", f.build_profile),
            status: match f.status {
                FindingStatus::Observed => arunika_fuzz_regression_db::FindingStatus::Observed,
                FindingStatus::Reproduced => arunika_fuzz_regression_db::FindingStatus::Reproduced,
                FindingStatus::Minimized => arunika_fuzz_regression_db::FindingStatus::Minimized,
                FindingStatus::Attributed => arunika_fuzz_regression_db::FindingStatus::Attributed,
                FindingStatus::Fixed => arunika_fuzz_regression_db::FindingStatus::Fixed,
                FindingStatus::RegressionPassed => {
                    arunika_fuzz_regression_db::FindingStatus::RegressionPassed
                }
            },
            created_at: SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs(),
            updated_at: SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs(),
            workload_info: arunika_fuzz_regression_db::WorkloadInfo {
                seed_hash: f.workload.seed_hash.clone(),
                cycles: f.workload.cycles,
                warmup_cycles: f.workload.warmup_cycles,
                cleanup_wait_ms: f.workload.cleanup_wait_ms,
                mutation_sequence: f.workload.mutation_sequence.clone(),
                build_config: f.workload.build_config.clone(),
                environment: f.workload.environment.clone(),
            },
            measurement_snapshot: arunika_fuzz_regression_db::MeasurementSnapshot {
                rss_baseline_mib: f.measurements.rss_baseline_mib,
                rss_final_mib: f.measurements.rss_final_mib,
                pss_baseline_mib: f.measurements.pss_baseline_mib,
                pss_final_mib: f.measurements.pss_final_mib,
                fd_delta: f.measurements.fd_delta,
                thread_delta: f.measurements.thread_delta,
                cpu_percent: f.measurements.cpu_percent,
                fps_avg: f.measurements.fps_avg,
                frame_time_p50_ms: f.measurements.frame_time_p50_ms,
                frame_time_p99_ms: f.measurements.frame_time_p99_ms,
            },
            analysis_info: arunika_fuzz_regression_db::AnalysisInfo {
                slope_mib_per_1000_cycles: f.analysis.slope_mib_per_1000_cycles,
                reproductions: f.analysis.reproductions,
                confidence: f.analysis.confidence,
                attributed_cause: f.analysis.attributed_cause.clone(),
            },
            reproducer_path: None,
            minimized_testcase: None,
            stack_trace: None,
            fix_commit: None,
        }
    }
}
