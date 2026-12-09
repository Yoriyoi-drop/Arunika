//! Resource Mutator - Mutasi resource Android (XML, drawable, values).

use rand::{Rng, thread_rng};
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Kesalahan mutasi resource.
#[derive(Debug, Error)]
pub enum ResourceMutatorError {
    #[error("berkas tidak ditemukan: {0}")]
    NotFound(String),
    #[error("gagal membaca: {0}")]
    ReadError(String),
    #[error("gagal menulis: {0}")]
    WriteError(String),
    #[error("mutasi tidak valid: {0}")]
    InvalidMutation(String),
}

/// Jenis mutasi resource.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ResourceMutationType {
    /// Ubah nilai string.
    StringValue,
    /// Ubah ukuran dimensi.
    DimensionValue,
    /// Ubah warna.
    ColorValue,
    /// Ubah boolean.
    BooleanValue,
    /// Ubah integer.
    IntegerValue,
    /// Tambahkan entri berduplikasi.
    DuplicateEntry,
    /// Hapus entri.
    RemoveEntry,
    /// Ubah nama resource.
    CorruptName,
}

/// Hasil mutasi resource.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResourceMutationResult {
    pub original_path: std::path::PathBuf,
    pub mutated_path: std::path::PathBuf,
    pub mutation_type: ResourceMutationType,
    pub original_size: usize,
    pub mutated_size: usize,
    pub applied_mutations: Vec<String>,
    pub mutated_entries: Vec<String>,
}

/// Mutator resource.
pub struct ResourceMutator {
    rng: rand::rngs::ThreadRng,
    mutation_probability: f64,
}

impl ResourceMutator {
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

    /// Mutasi berkas resource XML.
    pub fn mutate_xml(
        &mut self,
        input_path: &std::path::Path,
        output_path: &std::path::Path,
    ) -> Result<ResourceMutationResult, ResourceMutatorError> {
        let original_data = std::fs::read_to_string(input_path)
            .map_err(|e| ResourceMutatorError::ReadError(format!("gagal membaca XML: {e}")))?;
        let original_size = original_data.len();

        let mut mutated_data = original_data.clone();
        let mut applied_mutations = Vec::new();
        let mut mutated_entries = Vec::new();

        // Coba berbagai mutasi
        if self.rng.gen_bool(self.mutation_probability) {
            self.mutate_string_value(
                &mut mutated_data,
                &mut applied_mutations,
                &mut mutated_entries,
            )?;
        }

        if self.rng.gen_bool(self.mutation_probability) {
            self.mutate_dimension(
                &mut mutated_data,
                &mut applied_mutations,
                &mut mutated_entries,
            )?;
        }

        if self.rng.gen_bool(self.mutation_probability) {
            self.mutate_color(
                &mut mutated_data,
                &mut applied_mutations,
                &mut mutated_entries,
            )?;
        }

        if self.rng.gen_bool(self.mutation_probability) {
            self.mutate_boolean(
                &mut mutated_data,
                &mut applied_mutations,
                &mut mutated_entries,
            )?;
        }

        if self.rng.gen_bool(self.mutation_probability) {
            self.mutate_integer(
                &mut mutated_data,
                &mut applied_mutations,
                &mut mutated_entries,
            )?;
        }

        // Simpan hasil mutasi
        std::fs::write(output_path, &mutated_data).map_err(|e| {
            ResourceMutatorError::WriteError(format!("gagal menulis XML mutasi: {e}"))
        })?;

        Ok(ResourceMutationResult {
            original_path: input_path.to_path_buf(),
            mutated_path: output_path.to_path_buf(),
            mutation_type: ResourceMutationType::StringValue,
            original_size,
            mutated_size: mutated_data.len(),
            applied_mutations,
            mutated_entries,
        })
    }

    /// Mutasi nilai string.
    fn mutate_string_value(
        &mut self,
        data: &mut String,
        applied: &mut Vec<String>,
        entries: &mut Vec<String>,
    ) -> Result<(), ResourceMutatorError> {
        // Cari pattern string value
        if self.rng.gen_bool(0.5) {
            // Ubah string value
            let pattern = "value=\"";
            if let Some(pos) = data.find(pattern) {
                let start = pos + pattern.len();
                if let Some(end) = data[start..].find('"') {
                    let mut new_data = data.clone();
                    let replacement = format!("mutated_{}", self.rng.gen_range(1..=1000));
                    new_data.replace_range(start..start + end, &replacement);
                    *data = new_data;
                    applied.push(format!("mutate_string_value@{}", pos));
                    entries.push(format!("value@{}", pos));
                }
            }
        }

        Ok(())
    }

    /// Mutasi dimensi.
    fn mutate_dimension(
        &mut self,
        data: &mut String,
        applied: &mut Vec<String>,
        entries: &mut Vec<String>,
    ) -> Result<(), ResourceMutatorError> {
        // Cari pattern dimensi (dp, sp, px)
        for pattern in ["dp", "sp", "px"] {
            if let Some(pos) = data.find(pattern)
                && pos > 0
            {
                let start = pos.saturating_sub(10);
                let mut new_data = data.clone();
                // Ubah nilai sebelum unit
                if let Some(num_end) =
                    data[start..pos].rfind(|c: char| !c.is_ascii_digit() && c != '.' && c != '-')
                {
                    let num_start = start + num_end + 1;
                    let new_value = format!("{}", self.rng.gen_range(1..=5000));
                    new_data.replace_range(num_start..pos, &new_value);
                    *data = new_data;
                    applied.push(format!("mutate_dimension@{}", pos));
                    entries.push(format!("dimension@{}", pos));
                    return Ok(());
                }
            }
        }

        Ok(())
    }

    /// Mutasi warna.
    fn mutate_color(
        &mut self,
        data: &mut String,
        applied: &mut Vec<String>,
        entries: &mut Vec<String>,
    ) -> Result<(), ResourceMutatorError> {
        // Cari pattern warna (#RRGGBB atau #AARRGGBB)
        if let Some(pos) = data.find('#')
            && pos + 7 <= data.len()
        {
            let color_str = &data[pos..pos + 7];
            if color_str.chars().all(|c| c.is_ascii_hexdigit()) {
                let mut new_data = data.clone();
                let new_color = format!("#{:06X}", self.rng.gen_range(0..=0xFFFFFF));
                new_data.replace_range(pos..pos + 7, &new_color);
                *data = new_data;
                applied.push(format!("mutate_color@{}", pos));
                entries.push(format!("color@{}", pos));
                return Ok(());
            }
        }

        Ok(())
    }

    /// Mutasi boolean.
    fn mutate_boolean(
        &mut self,
        data: &mut String,
        applied: &mut Vec<String>,
        entries: &mut Vec<String>,
    ) -> Result<(), ResourceMutatorError> {
        // Cari pattern true/false
        for pattern in ["true", "false"] {
            if let Some(pos) = data.find(pattern) {
                let mut new_data = data.clone();
                let replacement = if pattern == "true" { "false" } else { "true" };
                new_data.replace_range(pos..pos + pattern.len(), replacement);
                *data = new_data;
                applied.push(format!("mutate_boolean@{}", pos));
                entries.push(format!("boolean@{}", pos));
                return Ok(());
            }
        }

        Ok(())
    }

    /// Mutasi integer.
    fn mutate_integer(
        &mut self,
        data: &mut String,
        applied: &mut Vec<String>,
        entries: &mut Vec<String>,
    ) -> Result<(), ResourceMutatorError> {
        // Cari pattern integer value
        if let Some(pos) = data.find("value=\"") {
            let start = pos + 7;
            if let Some(end) = data[start..].find('"') {
                let num_str = &data[start..start + end];
                if let Ok(mut val) = num_str.parse::<i32>() {
                    val = val.wrapping_add(self.rng.gen_range(-100..=100));
                    let mut new_data = data.clone();
                    new_data.replace_range(start..start + end, &val.to_string());
                    *data = new_data;
                    applied.push(format!("mutate_integer@{}", pos));
                    entries.push(format!("integer@{}", pos));
                    return Ok(());
                }
            }
        }

        Ok(())
    }
}

impl Default for ResourceMutator {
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
    fn mutate_xml_resource() {
        let mut mutator = ResourceMutator::new();
        mutator.set_mutation_probability(0.5);

        let mut file = NamedTempFile::new().unwrap();
        writeln!(file, "<?xml version=\"1.0\" encoding=\"utf-8\"?>").unwrap();
        writeln!(file, "<resources>").unwrap();
        writeln!(file, "  <string name=\"app_name\">MyApp</string>").unwrap();
        writeln!(file, "  <dimen name=\"margin\">16dp</dimen>").unwrap();
        writeln!(file, "  <color name=\"primary\">#FF0000</color>").unwrap();
        writeln!(file, "  <bool name=\"debug\">true</bool>").unwrap();
        writeln!(file, "  <integer name=\"count\">42</integer>").unwrap();
        writeln!(file, "</resources>").unwrap();
        file.flush().unwrap();

        let output = NamedTempFile::new().unwrap();

        let result = mutator.mutate_xml(file.path(), output.path()).unwrap();
        assert!(result.original_size > 0);
        assert!(result.mutated_size > 0);
    }

    #[test]
    fn mutation_probability_zero() {
        let mut mutator = ResourceMutator::new();
        mutator.set_mutation_probability(0.0);

        let mut file = NamedTempFile::new().unwrap();
        writeln!(
            file,
            "<resources><string name=\"test\">value</string></resources>"
        )
        .unwrap();
        file.flush().unwrap();

        let output = NamedTempFile::new().unwrap();

        let result = mutator.mutate_xml(file.path(), output.path()).unwrap();
        assert_eq!(result.applied_mutations.len(), 0);
    }

    #[test]
    fn file_not_found() {
        let mut mutator = ResourceMutator::new();
        let output = NamedTempFile::new().unwrap();

        let result =
            mutator.mutate_xml(std::path::Path::new("/nonexistent/file.xml"), output.path());
        assert!(result.is_err());
    }
}
