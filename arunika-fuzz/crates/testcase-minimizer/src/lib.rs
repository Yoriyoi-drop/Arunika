//! Testcase Minimizer - Memperkecil test case reproducer.
//!
//! Mengurangi test case yang menghasilkan temuan ke bentuk minimal
//! yang masih mereproduksi masalah yang sama.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use thiserror::Error;

/// Kesalahan minimizer.
#[derive(Debug, Error)]
pub enum MinimizerError {
    #[error("berkas tidak ditemukan: {0}")]
    NotFound(PathBuf),
    #[error("gagal membaca berkas: {0}")]
    ReadError(String),
    #[error("gagal menulis berkas: {0}")]
    WriteError(String),
    #[error("minimisasi gagal: {0}")]
    MinimizationError(String),
    #[error("reproduksi gagal: {0}")]
    ReproductionError(String),
    #[error("kesalahan I/O: {0}")]
    IoError(String),
}

/// Hasil minimasi test case.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MinimizationResult {
    pub original_path: PathBuf,
    pub minimized_path: PathBuf,
    pub original_size: usize,
    pub minimized_size: usize,
    pub reduction_percent: f64,
    pub reproduces_issue: bool,
    pub minimization_steps: u64,
    pub strategy_used: MinimizationStrategy,
}

/// Strategi minimasi.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MinimizationStrategy {
    /// Hapus bagian-bagian yang tidak diperlukan.
    DeltaDebugging,
    /// Coba hapus setiap byte/bagian secara individual.
    GranularDeletion,
    /// Coba substitusi dengan nilai default.
    ValueSubstitution,
    /// Coba reorganisasi struktur.
    StructureSimplification,
}

/// Minimizer untuk test case.
pub struct TestcaseMinimizer {
    max_iterations: u64,
    min_size: usize,
    strategy: MinimizationStrategy,
}

impl TestcaseMinimizer {
    /// Buat minimizer baru.
    pub fn new() -> Self {
        Self {
            max_iterations: 1000,
            min_size: 1,
            strategy: MinimizationStrategy::DeltaDebugging,
        }
    }

    /// Set strategi minimasi.
    pub fn set_strategy(&mut self, strategy: MinimizationStrategy) {
        self.strategy = strategy;
    }

    /// Set iterasi maksimum.
    pub fn set_max_iterations(&mut self, max: u64) {
        self.max_iterations = max;
    }

    /// Set ukuran minimum.
    pub fn set_min_size(&mut self, min: usize) {
        self.min_size = min;
    }

    /// Minimalkan test case.
    pub fn minimize(
        &mut self,
        input_path: &Path,
        output_path: &Path,
        reproducer: &dyn Reproducer,
    ) -> Result<MinimizationResult, MinimizerError> {
        let original_data = std::fs::read(input_path)
            .map_err(|e| MinimizerError::IoError(format!("gagal membaca input: {e}")))?;
        let original_size = original_data.len();

        let mut current_data = original_data.clone();
        let mut iterations = 0u64;

        match self.strategy {
            MinimizationStrategy::DeltaDebugging => {
                self.delta_debugging(&mut current_data, reproducer, &mut iterations)?;
            }
            MinimizationStrategy::GranularDeletion => {
                self.granular_deletion(&mut current_data, reproducer, &mut iterations)?;
            }
            MinimizationStrategy::ValueSubstitution => {
                self.value_substitution(&mut current_data, reproducer, &mut iterations)?;
            }
            MinimizationStrategy::StructureSimplification => {
                self.structure_simplification(&mut current_data, reproducer, &mut iterations)?;
            }
        }

        // Simpan hasil minimasi
        std::fs::write(output_path, &current_data)
            .map_err(|e| MinimizerError::IoError(format!("gagal menulis output: {e}")))?;

        let minimized_size = current_data.len();
        let reduction_percent = if original_size > 0 {
            (original_size - minimized_size) as f64 / original_size as f64 * 100.0
        } else {
            0.0
        };

        Ok(MinimizationResult {
            original_path: input_path.to_path_buf(),
            minimized_path: output_path.to_path_buf(),
            original_size,
            minimized_size,
            reduction_percent,
            reproduces_issue: reproducer.reproduces(&current_data)?,
            minimization_steps: iterations,
            strategy_used: self.strategy,
        })
    }

    /// Delta debugging: coba hapus setengah dari data secara rekursif.
    #[allow(clippy::ptr_arg)]
    fn delta_debugging(
        &self,
        data: &mut Vec<u8>,
        reproducer: &dyn Reproducer,
        iterations: &mut u64,
    ) -> Result<(), MinimizerError> {
        let mut start = 0;
        let mut end = data.len();

        while start < end && *iterations < self.max_iterations {
            let mid = (start + end) / 2;
            let mut reduced = data.clone();
            reduced.drain(start..mid);

            if reproducer.reproduces(&reduced)? {
                *data = reduced;
                end = mid;
            } else {
                start = mid + 1;
            }

            *iterations += 1;
        }

        Ok(())
    }

    /// Granular deletion: coba hapus setiap byte secara individual.
    #[allow(clippy::ptr_arg)]
    fn granular_deletion(
        &self,
        data: &mut Vec<u8>,
        reproducer: &dyn Reproducer,
        iterations: &mut u64,
    ) -> Result<(), MinimizerError> {
        let mut i = 0;
        while i < data.len() && *iterations < self.max_iterations {
            let mut reduced = data.clone();
            reduced.remove(i);

            if reproducer.reproduces(&reduced)? {
                *data = reduced;
                // Jangan increment i, coba indeks yang sama lagi
            } else {
                i += 1;
            }

            *iterations += 1;
        }

        Ok(())
    }

    /// Value substitution: coba ganti nilai dengan default.
    #[allow(clippy::ptr_arg)]
    fn value_substitution(
        &self,
        data: &mut Vec<u8>,
        reproducer: &dyn Reproducer,
        iterations: &mut u64,
    ) -> Result<(), MinimizerError> {
        let default_values: Vec<u8> = vec![0x00, 0xFF, 0x20, 0x0A];

        for &default_val in &default_values {
            if *iterations >= self.max_iterations {
                break;
            }

            for i in 0..data.len() {
                if *iterations >= self.max_iterations {
                    break;
                }

                let original_byte = data[i];
                if original_byte != default_val {
                    data[i] = default_val;
                    if reproducer.reproduces(data)? {
                        // Keep the change
                    } else {
                        data[i] = original_byte;
                    }
                }
                *iterations += 1;
            }
        }

        Ok(())
    }

    /// Structure simplification: coba hapus bagian struktur yang tidak diperlukan.
    #[allow(clippy::ptr_arg)]
    fn structure_simplification(
        &self,
        data: &mut Vec<u8>,
        reproducer: &dyn Reproducer,
        iterations: &mut u64,
    ) -> Result<(), MinimizerError> {
        // Implementasi sederhana: coba hapus blok-blok berukuran bervariasi
        let mut block_size = data.len() / 4;
        while block_size >= 1 && *iterations < self.max_iterations {
            let mut i = 0;
            while i + block_size <= data.len() && *iterations < self.max_iterations {
                let mut reduced = data.clone();
                reduced.drain(i..i + block_size);

                if reproducer.reproduces(&reduced)? {
                    *data = reduced;
                    i = 0; // Mulai dari awal lagi
                } else {
                    i += block_size;
                }

                *iterations += 1;
            }
            block_size /= 2;
        }

        Ok(())
    }
}

/// Trait untuk reproduksi issue.
pub trait Reproducer {
    /// Cek apakah input masih mereproduksi issue.
    fn reproduces(&self, input: &[u8]) -> Result<bool, MinimizerError>;
}

impl Default for TestcaseMinimizer {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use tempfile::NamedTempFile;

    struct TestReproducer;

    impl Reproducer for TestReproducer {
        fn reproduces(&self, input: &[u8]) -> Result<bool, MinimizerError> {
            // Reproduce jika input mengandung "CRASH"
            Ok(input.windows(b"CRASH".len()).any(|w| w == b"CRASH"))
        }
    }

    #[test]
    fn minimize_with_deletion() {
        let mut minimizer = TestcaseMinimizer::new();
        minimizer.set_strategy(MinimizationStrategy::GranularDeletion);

        let mut file = NamedTempFile::new().unwrap();
        write!(file, "PREFIX_CRASH_SUFFIX").unwrap();

        let output = NamedTempFile::new().unwrap();

        let result = minimizer
            .minimize(file.path(), output.path(), &TestReproducer)
            .unwrap();

        assert!(result.reproduces_issue);
        assert!(result.reduction_percent > 0.0);
        assert!(result.minimized_size < result.original_size);
        assert_eq!(result.strategy_used, MinimizationStrategy::GranularDeletion);
    }

    #[test]
    fn minimize_delta_debugging() {
        let mut minimizer = TestcaseMinimizer::new();
        minimizer.set_strategy(MinimizationStrategy::DeltaDebugging);

        let mut file = NamedTempFile::new().unwrap();
        write!(file, "AAAA_CRASH_BBBB").unwrap();

        let output = NamedTempFile::new().unwrap();

        let result = minimizer
            .minimize(file.path(), output.path(), &TestReproducer)
            .unwrap();

        assert!(result.reproduces_issue);
        assert!(result.minimized_size <= result.original_size);
    }

    #[test]
    fn non_reproducing_input() {
        let mut minimizer = TestcaseMinimizer::new();

        let mut file = NamedTempFile::new().unwrap();
        file.write_all(b"HELLO_WORLD").unwrap();

        let output = NamedTempFile::new().unwrap();

        let result = minimizer
            .minimize(file.path(), output.path(), &TestReproducer)
            .unwrap();

        assert!(!result.reproduces_issue);
    }
}
