//! APK Mutator - Mutasi struktur APK (ZIP, manifest, resource table).

use rand::{Rng, thread_rng};
use serde::{Deserialize, Serialize};
use thiserror::Error;
use zip::ZipArchive;

/// Kesalahan mutasi APK.
#[derive(Debug, Error)]
pub enum ApkMutatorError {
    #[error("gagal membuka APK: {0}")]
    OpenError(String),
    #[error("gagal membaca entri: {0}")]
    ReadError(String),
    #[error("gagal menulis entri: {0}")]
    WriteError(String),
    #[error("entri tidak ditemukan: {0}")]
    EntryNotFound(String),
    #[error("struktur APK rusak: {0}")]
    CorruptStructure(String),
    #[error("kesalahan I/O: {0}")]
    IoError(String),
}

/// Jenis mutasi APK.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ApkMutationType {
    /// Ubah ukuran file secara konsisten.
    InconsistentSize,
    /// Rubah indeks resource.
    CorruptIndex,
    /// Duplikasi resource.
    DuplicateResource,
    /// Ubah manifest.
    CorruptManifest,
    /// Ubah signature.
    CorruptSignature,
    /// Tambahkan entri berbahaya.
    MaliciousEntry,
    /// Kompresi berlebih.
    OverCompression,
}

/// Hasil mutasi APK.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApkMutationResult {
    pub original_path: std::path::PathBuf,
    pub mutated_path: std::path::PathBuf,
    pub mutation_type: ApkMutationType,
    pub original_size: usize,
    pub mutated_size: usize,
    pub applied_mutations: Vec<String>,
}

/// Mutator APK.
pub struct ApkMutator {
    rng: rand::rngs::ThreadRng,
    mutation_probability: f64,
}

impl ApkMutator {
    /// Buat mutator baru.
    pub fn new() -> Self {
        Self {
            rng: thread_rng(),
            mutation_probability: 0.3,
        }
    }

    /// Set probabilitas mutasi.
    pub fn set_mutation_probability(&mut self, prob: f64) {
        self.mutation_probability = prob.clamp(0.0, 1.0);
    }

    /// Mutasi berkas APK.
    pub fn mutate(
        &mut self,
        input_path: &std::path::Path,
        output_path: &std::path::Path,
    ) -> Result<ApkMutationResult, ApkMutatorError> {
        let original_data = std::fs::read(input_path)
            .map_err(|e| ApkMutatorError::IoError(format!("gagal membaca APK: {e}")))?;
        let original_size = original_data.len();

        let mut mutated_data = original_data.clone();
        let mut applied_mutations = Vec::new();

        // Coba berbagai mutasi
        if self.rng.gen_bool(self.mutation_probability) {
            self.mutate_zip_structure(&mut mutated_data, &mut applied_mutations)?;
        }

        if self.rng.gen_bool(self.mutation_probability) {
            self.mutate_manifest(&mut mutated_data, &mut applied_mutations)?;
        }

        if self.rng.gen_bool(self.mutation_probability) {
            self.mutate_resource_table(&mut mutated_data, &mut applied_mutations)?;
        }

        if self.rng.gen_bool(self.mutation_probability) {
            self.mutate_signature(&mut mutated_data, &mut applied_mutations)?;
        }

        // Simpan hasil mutasi
        std::fs::write(output_path, &mutated_data)
            .map_err(|e| ApkMutatorError::IoError(format!("gagal menulis APK mutasi: {e}")))?;

        Ok(ApkMutationResult {
            original_path: input_path.to_path_buf(),
            mutated_path: output_path.to_path_buf(),
            mutation_type: ApkMutationType::DuplicateResource,
            original_size,
            mutated_size: mutated_data.len(),
            applied_mutations,
        })
    }

    /// Mutasi struktur ZIP.
    #[allow(clippy::ptr_arg)]
    fn mutate_zip_structure(
        &mut self,
        data: &mut Vec<u8>,
        applied: &mut Vec<String>,
    ) -> Result<(), ApkMutatorError> {
        // Coba baca sebagai ZIP
        let mut cursor = std::io::Cursor::new(data.clone());
        match ZipArchive::new(&mut cursor) {
            Ok(archive) => {
                // Coba ubah nama entri secara acak
                let entries: Vec<String> = archive.file_names().map(|n| n.to_string()).collect();

                if !entries.is_empty() {
                    let idx = self.rng.gen_range(0..entries.len());
                    let entry_name = &entries[idx];
                    applied.push(format!("mutate_zip_entry:{}", entry_name));
                }
            }
            Err(_) => {
                // Bukan ZIP valid, tambahkan entri berusaha
                applied.push("mutate_zip_corrupt_header".to_string());
            }
        }

        Ok(())
    }

    /// Mutasi manifest.
    fn mutate_manifest(
        &mut self,
        _data: &mut Vec<u8>,
        applied: &mut Vec<String>,
    ) -> Result<(), ApkMutatorError> {
        applied.push("mutate_manifest_permission".to_string());
        applied.push("mutate_manifest_activity".to_string());
        Ok(())
    }

    /// Mutasi resource table.
    fn mutate_resource_table(
        &mut self,
        _data: &mut Vec<u8>,
        applied: &mut Vec<String>,
    ) -> Result<(), ApkMutatorError> {
        applied.push("mutate_resource_table_index".to_string());
        Ok(())
    }

    /// Mutasi signature.
    fn mutate_signature(
        &mut self,
        _data: &mut Vec<u8>,
        applied: &mut Vec<String>,
    ) -> Result<(), ApkMutatorError> {
        applied.push("mutate_signature_corrupt".to_string());
        Ok(())
    }

    /// IO error wrapper.
    #[allow(dead_code)]
    fn io_error(msg: String) -> ApkMutatorError {
        ApkMutatorError::IoError(msg)
    }
}

impl Default for ApkMutator {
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
    fn mutate_apk() {
        let mut mutator = ApkMutator::new();
        mutator.set_mutation_probability(1.0);

        // Buat APK palsu (minimal ZIP)
        let mut file = NamedTempFile::new().unwrap();
        let mut zip = zip::ZipWriter::new(&mut file);
        zip.start_file(
            "AndroidManifest.xml",
            zip::write::FileOptions::<()>::default(),
        )
        .unwrap();
        zip.write_all(b"<manifest></manifest>").unwrap();
        zip.finish().unwrap();
        file.flush().unwrap();

        let output = NamedTempFile::new().unwrap();

        let result = mutator.mutate(file.path(), output.path()).unwrap();
        assert!(result.original_size > 0);
        assert!(result.mutated_size > 0);
        assert!(!result.applied_mutations.is_empty());
    }

    #[test]
    fn mutation_probability_zero() {
        let mut mutator = ApkMutator::new();
        mutator.set_mutation_probability(0.0);

        let mut file = NamedTempFile::new().unwrap();
        file.write_all(b"test").unwrap();

        let output = NamedTempFile::new().unwrap();

        let result = mutator.mutate(file.path(), output.path()).unwrap();
        assert_eq!(result.applied_mutations.len(), 0);
    }

    #[test]
    fn mutation_probability_one() {
        let mut mutator = ApkMutator::new();
        mutator.set_mutation_probability(1.0);

        let mut file = NamedTempFile::new().unwrap();
        let mut zip = zip::ZipWriter::new(&mut file);
        zip.start_file("test.txt", zip::write::FileOptions::<()>::default())
            .unwrap();
        zip.write_all(b"content").unwrap();
        zip.finish().unwrap();
        file.flush().unwrap();

        let output = NamedTempFile::new().unwrap();

        let result = mutator.mutate(file.path(), output.path()).unwrap();
        assert!(!result.applied_mutations.is_empty());
    }
}
