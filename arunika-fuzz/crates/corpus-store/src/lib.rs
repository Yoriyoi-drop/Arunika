//! Corpus Store - Penyimpanan dan manajemen seed corpus untuk fuzzing.
//!
//! Mengelola seed APK, DEX, resource, dan input lainnya yang digunakan
//! sebagai titik awal mutasi. Setiap seed dicatat dengan hash SHA-256
//! untuk reproducibility.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use thiserror::Error;

/// Kesalahan corpus store.
#[derive(Debug, Error)]
pub enum CorpusError {
    #[error("berkas tidak ditemukan: {0}")]
    NotFound(PathBuf),
    #[error("gagal membaca berkas: {0}")]
    IoError(String),
    #[error("hash tidak valid: {0}")]
    InvalidHash(String),
    #[error("seed sudah terdaftar: {0}")]
    DuplicateSeed(String),
}

/// Satu entri seed dalam corpus.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SeedEntry {
    /// Hash SHA-256 konten seed.
    pub hash: String,
    /// Path berkas asli.
    pub path: PathBuf,
    /// Ukuran berkas dalam byte.
    pub size: usize,
    /// Jenis seed: apk, dex, resource, ui_sequence, lifecycle.
    pub seed_type: SeedType,
    /// Daftar mutasi yang telah diterapkan.
    pub mutations: Vec<String>,
    /// Timestamp pertama kali ditambahkan.
    pub added_at: u64,
    /// Jumlah kali seed digunakan dalam kampanye.
    pub usage_count: u64,
    /// Temuan yang dihasilkan dari seed ini.
    pub findings: Vec<String>,
}

/// Jenis seed corpus.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SeedType {
    Apk,
    Dex,
    Resource,
    UiSequence,
    LifecycleTrace,
    JniBoundary,
}

/// Store untuk seed corpus.
pub struct CorpusStore {
    /// Direktori penyimpanan corpus.
    #[allow(dead_code)]
    root: PathBuf,
    /// Index seed berdasarkan hash.
    seeds: HashMap<String, SeedEntry>,
    /// Index seed berdasarkan jenis.
    seeds_by_type: HashMap<SeedType, Vec<String>>,
}

impl CorpusStore {
    /// Buat store baru di direktori tertentu.
    pub fn new(root: PathBuf) -> Result<Self, CorpusError> {
        std::fs::create_dir_all(&root)
            .map_err(|e| CorpusError::IoError(format!("gagal membuat direktori corpus: {e}")))?;

        Ok(Self {
            root,
            seeds: HashMap::new(),
            seeds_by_type: HashMap::new(),
        })
    }

    /// Daftarkan seed berkas ke store.
    pub fn register_seed(&mut self, path: &Path) -> Result<(), CorpusError> {
        let contents = std::fs::read(path)
            .map_err(|e| CorpusError::IoError(format!("gagal membaca seed: {e}")))?;

        let hash = compute_sha256(&contents);
        let size = contents.len();
        let seed_type = infer_seed_type(path);

        if self.seeds.contains_key(&hash) {
            return Err(CorpusError::DuplicateSeed(hash.clone()));
        }

        let entry = SeedEntry {
            hash: hash.clone(),
            path: path.to_path_buf(),
            size,
            seed_type,
            mutations: Vec::new(),
            added_at: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs(),
            usage_count: 0,
            findings: Vec::new(),
        };

        self.seeds.insert(hash.clone(), entry);
        self.seeds_by_type.entry(seed_type).or_default().push(hash);

        Ok(())
    }

    /// Muat seed berdasarkan hash.
    pub fn load_seed(&self, path: &Path) -> Option<SeedEntry> {
        let contents = std::fs::read(path).ok()?;
        let hash = compute_sha256(&contents);
        self.seeds.get(&hash).cloned()
    }

    /// Dapatkan seed berdasarkan hash.
    pub fn get_seed(&self, hash: &str) -> Option<&SeedEntry> {
        self.seeds.get(hash)
    }

    /// Dapatkan semua seed jenis tertentu.
    pub fn seeds_of_type(&self, seed_type: SeedType) -> Vec<&SeedEntry> {
        self.seeds_by_type
            .get(&seed_type)
            .map(|hashes| hashes.iter().filter_map(|h| self.seeds.get(h)).collect())
            .unwrap_or_default()
    }

    /// Semua seed.
    pub fn all_seeds(&self) -> Vec<&SeedEntry> {
        self.seeds.values().collect()
    }

    /// Tandai seed sebagai digunakan.
    pub fn mark_used(&mut self, hash: &str) {
        if let Some(entry) = self.seeds.get_mut(hash) {
            entry.usage_count += 1;
        }
    }

    /// Tandai temuan dari seed.
    pub fn add_finding(&mut self, hash: &str, finding_id: String) {
        if let Some(entry) = self.seeds.get_mut(hash) {
            entry.findings.push(finding_id);
        }
    }

    /// Jumlah total seed.
    pub fn len(&self) -> usize {
        self.seeds.len()
    }

    pub fn is_empty(&self) -> bool {
        self.seeds.is_empty()
    }
}

/// Hitung hash SHA-256 dari konten.
fn compute_sha256(contents: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(contents);
    format!("{:x}", hasher.finalize())
}

/// Infer jenis seed dari path berkas.
fn infer_seed_type(path: &Path) -> SeedType {
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase());
    let name = path.file_name().map(|n| n.to_string_lossy().to_lowercase());

    match ext.as_deref() {
        Some("apk") => SeedType::Apk,
        Some("dex") => SeedType::Dex,
        Some("arsc") => SeedType::Resource,
        Some("xml") => SeedType::Resource,
        _ => {
            let name_str = name.as_deref().unwrap_or("");
            if name_str == "lifecycle" || name_str.contains("lifecycle") {
                SeedType::LifecycleTrace
            } else if name_str.contains("ui") || name_str.contains("event") {
                SeedType::UiSequence
            } else if name_str.contains("jni") || name_str.contains("native") {
                SeedType::JniBoundary
            } else {
                SeedType::Resource
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use tempfile::NamedTempFile;

    #[test]
    fn register_and_load_seed() {
        let mut store = CorpusStore::new(PathBuf::from("/tmp/test_corpus")).unwrap();
        let mut file = NamedTempFile::new().unwrap();
        file.write_all(b"test apk content").unwrap();
        let path = file.path().to_path_buf();
        let apk_path = path.with_extension("apk");
        std::fs::rename(&path, &apk_path).unwrap();

        store.register_seed(&apk_path).unwrap();
        assert_eq!(store.len(), 1);

        let loaded = store.load_seed(&apk_path).unwrap();
        assert_eq!(loaded.size, 16);
        assert_eq!(loaded.seed_type, SeedType::Apk);
    }

    #[test]
    fn duplicate_seed_rejected() {
        let mut store = CorpusStore::new(PathBuf::from("/tmp/test_corpus2")).unwrap();
        let mut file = NamedTempFile::new().unwrap();
        file.write_all(b"duplicate content").unwrap();

        store.register_seed(file.path()).unwrap();
        assert!(store.register_seed(file.path()).is_err());
    }

    #[test]
    fn seeds_by_type() {
        let mut store = CorpusStore::new(PathBuf::from("/tmp/test_corpus3")).unwrap();

        let mut apk_file = NamedTempFile::new().unwrap();
        apk_file.write_all(b"apk content").unwrap();
        let apk_path = apk_file.path().with_extension("apk");
        std::fs::rename(apk_file.path(), &apk_path).unwrap();
        store.register_seed(&apk_path).unwrap();

        let mut dex_file = NamedTempFile::new().unwrap();
        dex_file.write_all(b"dex content").unwrap();
        let dex_path = dex_file.path().with_extension("dex");
        std::fs::rename(dex_file.path(), &dex_path).unwrap();
        store.register_seed(&dex_path).unwrap();

        let apks = store.seeds_of_type(SeedType::Apk);
        assert_eq!(apks.len(), 1);

        let dexs = store.seeds_of_type(SeedType::Dex);
        assert_eq!(dexs.len(), 1);
    }
}
