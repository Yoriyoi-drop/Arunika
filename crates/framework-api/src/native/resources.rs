#[allow(unused_imports)]
use arunika_dex_engine::{Heap, Object, Value};
use arunika_sandbox_manager::{AssetSource, ConfinedFileSystem};

#[allow(dead_code)]
impl super::AndroidNativeMethods {
    /// Resolusi nama resource ke id sintetik berdasarkan entri `res/` yang ada.
    pub(crate) fn resource_entry_matches(entry: &str, def_type: Option<&str>, name: &str) -> bool {
        let mut parts = entry.splitn(2, '/');
        let folder = parts.next().unwrap_or("");
        let file = parts.next().unwrap_or("");
        let stem = file.rsplit_once('.').map(|(left, _)| left).unwrap_or(file);
        let type_ok = match def_type {
            Some(type_name) => folder == type_name || folder.split('-').next() == Some(type_name),
            None => true,
        };
        type_ok && stem == name
    }

    pub(crate) fn resolve_resource(
        &self,
        name: Option<&str>,
        def_type: Option<&str>,
    ) -> Option<i32> {
        let resources = self.resources.as_ref()?;
        let names = resources.entries().ok()?;
        let name = name?;
        // Prefiks kualifier (mis. `layout-land`) hanya dipakai bila tidak ada
        // entri dasar dengan tipe yang persis sama, agar resource default
        // (tanpa kualifier) dipilih terlebih dahulu.
        let exact = names.iter().position(|entry| {
            let folder = entry.split('/').next().unwrap_or("");
            folder == def_type.unwrap_or(folder)
                && Self::resource_entry_matches(entry, def_type, name)
        });
        if let Some(index) = exact {
            return Some((index + 1) as i32);
        }
        names
            .iter()
            .position(|entry| Self::resource_entry_matches(entry, def_type, name))
            .map(|index| (index + 1) as i32)
    }

    /// Baca resource mentah berdasarkan id sintetik yang dihasilkan
    /// `resolve_resource`.
    pub(crate) fn read_resource(&self, id: i32) -> Option<Vec<u8>> {
        let resources = self.resources.as_ref()?;
        let names = resources.entries().ok()?;
        let index = usize::try_from(id).ok()?.checked_sub(1)?;
        let entry = names.get(index)?;
        resources.read(entry).ok()?
    }

    pub(crate) fn require_assets(&self) -> Result<&dyn AssetSource, String> {
        self.assets
            .as_deref()
            .ok_or_else(|| "runtime tidak diberi akses aset APK".to_string())
    }

    pub(crate) fn require_file_system(&self) -> Result<&dyn ConfinedFileSystem, String> {
        self.file_system
            .as_deref()
            .ok_or_else(|| "runtime tidak diberi akses berkas aplikasi".to_string())
    }
}
