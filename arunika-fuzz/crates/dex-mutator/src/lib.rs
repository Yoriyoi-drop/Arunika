//! DEX Mutator - Mutasi instruksi, tipe, dan control flow DEX.

use rand::{Rng, thread_rng};
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Kesalahan mutasi DEX.
#[derive(Debug, Error)]
pub enum DexMutatorError {
    #[error("DEX terlalu pendek: {0}")]
    TooShort(usize),
    #[error("offset tidak valid: {0}")]
    InvalidOffset(usize),
    #[error("mutasi tidak valid: {0}")]
    InvalidMutation(String),
}

/// Jenis mutasi DEX.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DexMutationType {
    /// Ubah register target.
    InvalidRegister,
    /// Ubah opcode.
    CorruptOpcode,
    /// Ubah immediate value.
    ExtremeImmediate,
    /// Ubah branch target.
    BranchExtreme,
    /// Ubah tipe data.
    CorruptType,
    /// Ubah method reference.
    CorruptMethodRef,
    /// Ubah field reference.
    CorruptFieldRef,
    /// String corrupt.
    CorruptString,
}

/// Hasil mutasi DEX.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DexMutationResult {
    pub original_path: std::path::PathBuf,
    pub mutated_path: std::path::PathBuf,
    pub mutation_type: DexMutationType,
    pub original_size: usize,
    pub mutated_size: usize,
    pub applied_mutations: Vec<String>,
    pub mutated_offsets: Vec<usize>,
}

/// Mutator DEX.
pub struct DexMutator {
    rng: rand::rngs::ThreadRng,
    mutation_probability: f64,
}

impl DexMutator {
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

    /// Mutasi berkas DEX.
    pub fn mutate(
        &mut self,
        input_path: &std::path::Path,
        output_path: &std::path::Path,
    ) -> Result<DexMutationResult, DexMutatorError> {
        let original_data = std::fs::read(input_path)
            .map_err(|e| DexMutatorError::InvalidMutation(format!("gagal membaca DEX: {e}")))?;
        let original_size = original_data.len();

        if original_size < 112 {
            return Err(DexMutatorError::TooShort(original_size));
        }

        let mut mutated_data = original_data.clone();
        let mut applied_mutations = Vec::new();
        let mut mutated_offsets = Vec::new();

        // Validasi magic DEX
        if &mutated_data[0..8] != b"dex\n035\0" {
            return Err(DexMutatorError::InvalidMutation(
                "bukan berkas DEX valid".to_string(),
            ));
        }

        // Coba berbagai mutasi
        if self.rng.gen_bool(self.mutation_probability) {
            self.mutate_opcode(
                &mut mutated_data,
                &mut applied_mutations,
                &mut mutated_offsets,
            )?;
        }

        if self.rng.gen_bool(self.mutation_probability) {
            self.mutate_register(
                &mut mutated_data,
                &mut applied_mutations,
                &mut mutated_offsets,
            )?;
        }

        if self.rng.gen_bool(self.mutation_probability) {
            self.mutate_immediate(
                &mut mutated_data,
                &mut applied_mutations,
                &mut mutated_offsets,
            )?;
        }

        if self.rng.gen_bool(self.mutation_probability) {
            self.mutate_branch(
                &mut mutated_data,
                &mut applied_mutations,
                &mut mutated_offsets,
            )?;
        }

        if self.rng.gen_bool(self.mutation_probability) {
            self.mutate_type(
                &mut mutated_data,
                &mut applied_mutations,
                &mut mutated_offsets,
            )?;
        }

        // Simpan hasil mutasi
        std::fs::write(output_path, &mutated_data).map_err(|e| {
            DexMutatorError::InvalidMutation(format!("gagal menulis DEX mutasi: {e}"))
        })?;

        Ok(DexMutationResult {
            original_path: input_path.to_path_buf(),
            mutated_path: output_path.to_path_buf(),
            mutation_type: DexMutationType::CorruptOpcode,
            original_size,
            mutated_size: mutated_data.len(),
            applied_mutations,
            mutated_offsets,
        })
    }

    /// Mutasi opcode.
    #[allow(clippy::ptr_arg)]
    fn mutate_opcode(
        &mut self,
        data: &mut Vec<u8>,
        applied: &mut Vec<String>,
        offsets: &mut Vec<usize>,
    ) -> Result<(), DexMutatorError> {
        // Cari offset kode (setelah header 112 byte)
        let code_offset = 112;
        if data.len() <= code_offset + 4 {
            return Ok(());
        }

        let idx = self.rng.gen_range(code_offset..data.len() - 1);
        let original_opcode = data[idx];
        data[idx] = original_opcode.wrapping_add(self.rng.gen_range(1..=10));

        applied.push(format!("mutate_opcode@{}", idx));
        offsets.push(idx);

        Ok(())
    }

    /// Mutasi register.
    #[allow(clippy::ptr_arg)]
    fn mutate_register(
        &mut self,
        data: &mut Vec<u8>,
        applied: &mut Vec<String>,
        offsets: &mut Vec<usize>,
    ) -> Result<(), DexMutatorError> {
        let code_offset = 112;
        if data.len() <= code_offset + 4 {
            return Ok(());
        }

        let idx = self.rng.gen_range(code_offset..data.len() - 1);
        let original_reg = data[idx];
        data[idx] = original_reg.wrapping_add(self.rng.gen_range(1..=15));

        applied.push(format!("mutate_register@{}", idx));
        offsets.push(idx);

        Ok(())
    }

    /// Mutasi immediate value.
    #[allow(clippy::ptr_arg)]
    fn mutate_immediate(
        &mut self,
        data: &mut Vec<u8>,
        applied: &mut Vec<String>,
        offsets: &mut Vec<usize>,
    ) -> Result<(), DexMutatorError> {
        let code_offset = 112;
        if data.len() <= code_offset + 4 {
            return Ok(());
        }

        let idx = self.rng.gen_range(code_offset..data.len() - 4);
        let original_imm: u32 =
            u32::from_le_bytes([data[idx], data[idx + 1], data[idx + 2], data[idx + 3]]);
        let new_imm = original_imm.wrapping_add(self.rng.gen_range(1..=0xFFFF));
        data[idx..idx + 4].copy_from_slice(&new_imm.to_le_bytes());

        applied.push(format!("mutate_immediate@{}", idx));
        offsets.push(idx);

        Ok(())
    }

    /// Mutasi branch target.
    #[allow(clippy::ptr_arg)]
    fn mutate_branch(
        &mut self,
        data: &mut Vec<u8>,
        applied: &mut Vec<String>,
        offsets: &mut Vec<usize>,
    ) -> Result<(), DexMutatorError> {
        let code_offset = 112;
        if data.len() <= code_offset + 4 {
            return Ok(());
        }

        let idx = self.rng.gen_range(code_offset..data.len() - 4);
        let original_target: i32 =
            i32::from_le_bytes([data[idx], data[idx + 1], data[idx + 2], data[idx + 3]]);
        let new_target = original_target.wrapping_add(self.rng.gen_range(-0x1000..=0x1000));
        data[idx..idx + 4].copy_from_slice(&new_target.to_le_bytes());

        applied.push(format!("mutate_branch@{}", idx));
        offsets.push(idx);

        Ok(())
    }

    /// Mutasi tipe data.
    #[allow(clippy::ptr_arg)]
    fn mutate_type(
        &mut self,
        data: &mut Vec<u8>,
        applied: &mut Vec<String>,
        offsets: &mut Vec<usize>,
    ) -> Result<(), DexMutatorError> {
        let code_offset = 112;
        if data.len() <= code_offset + 4 {
            return Ok(());
        }

        let idx = self.rng.gen_range(code_offset..data.len() - 4);
        let original_type: u32 =
            u32::from_le_bytes([data[idx], data[idx + 1], data[idx + 2], data[idx + 3]]);
        let new_type = original_type.wrapping_mul(2).wrapping_add(1);
        data[idx..idx + 4].copy_from_slice(&new_type.to_le_bytes());

        applied.push(format!("mutate_type@{}", idx));
        offsets.push(idx);

        Ok(())
    }
}

impl Default for DexMutator {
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
    fn mutate_dex() {
        let mut mutator = DexMutator::new();
        mutator.set_mutation_probability(0.5);

        // Buat DEX palsu (minimal header)
        let mut file = NamedTempFile::new().unwrap();
        file.write_all(b"dex\n035\0").unwrap();
        // Isi sisa header dengan nol
        for _ in 8..112 {
            file.write_all(b"\0").unwrap();
        }
        file.flush().unwrap();

        let output = NamedTempFile::new().unwrap();

        let result = mutator.mutate(file.path(), output.path()).unwrap();
        assert!(result.original_size > 0);
        assert!(result.mutated_size > 0);
    }

    #[test]
    fn mutation_probability_zero() {
        let mut mutator = DexMutator::new();
        mutator.set_mutation_probability(0.0);

        let mut file = NamedTempFile::new().unwrap();
        file.write_all(b"dex\n035\0").unwrap();
        for _ in 8..112 {
            file.write_all(b"\0").unwrap();
        }
        file.flush().unwrap();

        let output = NamedTempFile::new().unwrap();

        let result = mutator.mutate(file.path(), output.path()).unwrap();
        assert_eq!(result.applied_mutations.len(), 0);
    }

    #[test]
    fn invalid_dex_rejected() {
        let mut mutator = DexMutator::new();
        let mut file = NamedTempFile::new().unwrap();
        file.write_all(b"not a dex file").unwrap();
        let output = NamedTempFile::new().unwrap();

        let result = mutator.mutate(file.path(), output.path());
        assert!(result.is_err());
    }
}
