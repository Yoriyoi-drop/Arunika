//! Regression Database - Database temuan dan regresi.
//!
//! Menyimpan setiap temuan sebagai kasus regresi permanen dengan status
//! temuan: observed → reproduced → minimized → attributed → fixed → regression_passed.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use thiserror::Error;
use uuid::Uuid;

/// Kesalahan regression db.
#[derive(Debug, Error)]
pub enum RegressionDbError {
    #[error("temuan tidak ditemukan: {0}")]
    NotFound(Uuid),
    #[error("gagal membaca database: {0}")]
    IoError(String),
    #[error("gagal serialisasi: {0}")]
    SerializationError(String),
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

/// Prioritas temuan.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FindingPriority {
    P0 = 0,
    P1 = 1,
    P2 = 2,
    P3 = 3,
}

/// Informasi workload.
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

/// Snapshot pengukuran.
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

/// Informasi analisis.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AnalysisInfo {
    pub slope_mib_per_1000_cycles: Option<f64>,
    pub reproductions: u64,
    pub confidence: f64,
    pub attributed_cause: Option<String>,
}

/// Temuan yang tersimpan di database.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoredFinding {
    pub id: Uuid,
    pub category: String,
    pub severity: FindingPriority,
    pub target: String,
    pub platform: String,
    pub build_profile: String,
    pub status: FindingStatus,
    pub created_at: u64,
    pub updated_at: u64,
    pub workload_info: WorkloadInfo,
    pub measurement_snapshot: MeasurementSnapshot,
    pub analysis_info: AnalysisInfo,
    pub reproducer_path: Option<PathBuf>,
    pub minimized_testcase: Option<PathBuf>,
    pub stack_trace: Option<String>,
    pub fix_commit: Option<String>,
}

/// Database regresi.
pub struct RegressionDb {
    findings: HashMap<Uuid, StoredFinding>,
    #[allow(dead_code)]
    storage_dir: PathBuf,
}

impl RegressionDb {
    /// Buat database baru.
    pub fn new(storage_dir: PathBuf) -> Result<Self, RegressionDbError> {
        std::fs::create_dir_all(&storage_dir)
            .map_err(|e| RegressionDbError::IoError(format!("gagal membuat direktori: {e}")))?;

        Ok(Self {
            findings: HashMap::new(),
            storage_dir,
        })
    }

    /// Simpan temuan baru.
    pub fn insert(&mut self, finding: StoredFinding) -> Uuid {
        let id = finding.id;
        self.findings.insert(id, finding);
        id
    }

    /// Cari temuan berdasarkan ID.
    pub fn find(&self, id: Uuid) -> Option<StoredFinding> {
        self.findings.get(&id).cloned()
    }

    /// Update status temuan.
    pub fn update_status(
        &mut self,
        id: Uuid,
        status: FindingStatus,
    ) -> Result<(), RegressionDbError> {
        if let Some(finding) = self.findings.get_mut(&id) {
            finding.status = status;
            finding.updated_at = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs();
            Ok(())
        } else {
            Err(RegressionDbError::NotFound(id))
        }
    }

    /// Dapatkan semua temuan dengan status tertentu.
    pub fn findings_by_status(&self, status: FindingStatus) -> Vec<&StoredFinding> {
        self.findings
            .values()
            .filter(|f| f.status == status)
            .collect()
    }

    /// Dapatkan semua temuan dengan prioritas tertentu.
    pub fn findings_by_priority(&self, priority: FindingPriority) -> Vec<&StoredFinding> {
        self.findings
            .values()
            .filter(|f| f.severity == priority)
            .collect()
    }

    /// Dapatkan semua temuan yang belum direproduksi.
    pub fn unreproduced_findings(&self) -> Vec<&StoredFinding> {
        self.findings
            .values()
            .filter(|f| f.status == FindingStatus::Observed)
            .collect()
    }

    /// Dapatkan semua temuan yang sudah direproduksi tetapi belum diminimalkan.
    pub fn unreduced_findings(&self) -> Vec<&StoredFinding> {
        self.findings
            .values()
            .filter(|f| f.status == FindingStatus::Reproduced)
            .collect()
    }

    /// Set reproducer path untuk temuan.
    pub fn set_reproducer(&mut self, id: Uuid, path: PathBuf) -> Result<(), RegressionDbError> {
        if let Some(finding) = self.findings.get_mut(&id) {
            finding.reproducer_path = Some(path);
            Ok(())
        } else {
            Err(RegressionDbError::NotFound(id))
        }
    }

    /// Set minimized testcase untuk temuan.
    pub fn set_minimized_testcase(
        &mut self,
        id: Uuid,
        path: PathBuf,
    ) -> Result<(), RegressionDbError> {
        if let Some(finding) = self.findings.get_mut(&id) {
            finding.minimized_testcase = Some(path);
            Ok(())
        } else {
            Err(RegressionDbError::NotFound(id))
        }
    }

    /// Set stack trace untuk temuan crash.
    pub fn set_stack_trace(&mut self, id: Uuid, trace: String) -> Result<(), RegressionDbError> {
        if let Some(finding) = self.findings.get_mut(&id) {
            finding.stack_trace = Some(trace);
            Ok(())
        } else {
            Err(RegressionDbError::NotFound(id))
        }
    }

    /// Set fix commit untuk temuan yang sudah diperbaiki.
    pub fn set_fix_commit(&mut self, id: Uuid, commit: String) -> Result<(), RegressionDbError> {
        if let Some(finding) = self.findings.get_mut(&id) {
            finding.fix_commit = Some(commit);
            Ok(())
        } else {
            Err(RegressionDbError::NotFound(id))
        }
    }

    /// Tandai temuan sebagai fixed.
    pub fn mark_fixed(&mut self, id: Uuid) -> Result<(), RegressionDbError> {
        self.update_status(id, FindingStatus::Fixed)
    }

    /// Tandai temuan sebagai regression passed.
    pub fn mark_regression_passed(&mut self, id: Uuid) -> Result<(), RegressionDbError> {
        self.update_status(id, FindingStatus::RegressionPassed)
    }

    /// Jumlah total temuan.
    pub fn len(&self) -> usize {
        self.findings.len()
    }

    pub fn is_empty(&self) -> bool {
        self.findings.is_empty()
    }
}

impl Default for RegressionDb {
    fn default() -> Self {
        Self::new(PathBuf::from("./regression-db")).unwrap()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    #[test]
    fn insert_and_find() {
        let mut db = RegressionDb::new(PathBuf::from("/tmp/test_regression_db")).unwrap();

        let finding = StoredFinding {
            id: Uuid::new_v4(),
            category: "rss_growth".to_string(),
            severity: FindingPriority::P1,
            target: "dex-engine".to_string(),
            platform: "linux".to_string(),
            build_profile: "release".to_string(),
            status: FindingStatus::Observed,
            created_at: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs(),
            updated_at: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs(),
            workload_info: WorkloadInfo {
                seed_hash: "abc123".to_string(),
                cycles: 5000,
                warmup_cycles: 200,
                cleanup_wait_ms: 2000,
                mutation_sequence: vec!["mutate1".to_string(), "mutate2".to_string()],
                build_config: "release".to_string(),
                environment: "linux-x86_64".to_string(),
            },
            measurement_snapshot: MeasurementSnapshot {
                rss_baseline_mib: 100.0,
                rss_final_mib: 150.0,
                pss_baseline_mib: 80.0,
                pss_final_mib: 120.0,
                fd_delta: 0,
                thread_delta: 0,
                cpu_percent: 15.0,
                fps_avg: Some(55.0),
                frame_time_p50_ms: Some(18.0),
                frame_time_p99_ms: Some(33.0),
            },
            analysis_info: AnalysisInfo {
                slope_mib_per_1000_cycles: Some(10.0),
                reproductions: 1,
                confidence: 0.8,
                attributed_cause: Some("native heap growth".to_string()),
            },
            reproducer_path: None,
            minimized_testcase: None,
            stack_trace: None,
            fix_commit: None,
        };

        let id = finding.id;
        db.insert(finding);

        let found = db.find(id).unwrap();
        assert_eq!(found.category, "rss_growth");
        assert_eq!(found.severity, FindingPriority::P1);
    }

    #[test]
    fn unreproduced_findings() {
        let mut db = RegressionDb::new(PathBuf::from("/tmp/test_regression_db2")).unwrap();
        assert_eq!(db.unreproduced_findings().len(), 0);

        // Tambahkan temuan observed
        let finding = StoredFinding {
            id: Uuid::new_v4(),
            category: "rss_growth".to_string(),
            severity: FindingPriority::P1,
            target: "test".to_string(),
            platform: "linux".to_string(),
            build_profile: "release".to_string(),
            status: FindingStatus::Observed,
            created_at: 0,
            updated_at: 0,
            workload_info: WorkloadInfo {
                seed_hash: "test".to_string(),
                cycles: 100,
                warmup_cycles: 10,
                cleanup_wait_ms: 1000,
                mutation_sequence: vec![],
                build_config: "debug".to_string(),
                environment: "test".to_string(),
            },
            measurement_snapshot: MeasurementSnapshot {
                rss_baseline_mib: 100.0,
                rss_final_mib: 110.0,
                pss_baseline_mib: 80.0,
                pss_final_mib: 90.0,
                fd_delta: 0,
                thread_delta: 0,
                cpu_percent: 10.0,
                fps_avg: None,
                frame_time_p50_ms: None,
                frame_time_p99_ms: None,
            },
            analysis_info: AnalysisInfo {
                slope_mib_per_1000_cycles: Some(5.0),
                reproductions: 1,
                confidence: 0.5,
                attributed_cause: None,
            },
            reproducer_path: None,
            minimized_testcase: None,
            stack_trace: None,
            fix_commit: None,
        };
        db.insert(finding);

        assert_eq!(db.unreproduced_findings().len(), 1);
    }

    #[test]
    fn mark_fixed() {
        let mut db = RegressionDb::new(PathBuf::from("/tmp/test_regression_db3")).unwrap();

        let finding = StoredFinding {
            id: Uuid::new_v4(),
            category: "crash".to_string(),
            severity: FindingPriority::P0,
            target: "test".to_string(),
            platform: "linux".to_string(),
            build_profile: "debug".to_string(),
            status: FindingStatus::Observed,
            created_at: 0,
            updated_at: 0,
            workload_info: WorkloadInfo {
                seed_hash: "test".to_string(),
                cycles: 100,
                warmup_cycles: 10,
                cleanup_wait_ms: 1000,
                mutation_sequence: vec![],
                build_config: "debug".to_string(),
                environment: "test".to_string(),
            },
            measurement_snapshot: MeasurementSnapshot {
                rss_baseline_mib: 100.0,
                rss_final_mib: 100.0,
                pss_baseline_mib: 80.0,
                pss_final_mib: 80.0,
                fd_delta: 0,
                thread_delta: 0,
                cpu_percent: 10.0,
                fps_avg: None,
                frame_time_p50_ms: None,
                frame_time_p99_ms: None,
            },
            analysis_info: AnalysisInfo {
                slope_mib_per_1000_cycles: None,
                reproductions: 1,
                confidence: 1.0,
                attributed_cause: Some("null pointer".to_string()),
            },
            reproducer_path: None,
            minimized_testcase: None,
            stack_trace: None,
            fix_commit: None,
        };
        let id = finding.id;
        db.insert(finding);

        db.mark_fixed(id).unwrap();
        let found = db.find(id).unwrap();
        assert_eq!(found.status, FindingStatus::Fixed);
    }
}
