//! Pemuatan dan parsing library ELF native.
//!
//! Modul ini menyediakan `ElfLibrary` yang uraikan header ELF, muat segment
//! program (PT_LOAD) ke memori host, dan uraikan tabel simbol. Tidak ada
//! translasi instruksi ARM/aarch64 — eksekusi kode native asli masih dilakukan
//! fase lanjut.

use crate::JniError;
use crate::JniResult;
use std::collections::HashMap;
use std::path::Path;

/// Informasi satu segment PT_LOAD dari berkas ELF.
#[derive(Debug, Clone)]
pub struct SegmentInfo {
    /// Alamat virtual segment dalam ruang alamat library.
    pub vaddr: u64,
    /// Ukuran segment dalam memori (termasuk BSS yang di-zero).
    pub memsz: u64,
    /// Ukuran segment dalam berkas (tidak termasuk BSS).
    pub filesz: u64,
    /// Offset segment dalam berkas ELF.
    pub offset: u64,
    /// Flag akses (PF_R, PF_W, PF_X).
    pub flags: u32,
}

/// Library ELF native yang telah dimuat (segment program dan tabel simbol).
#[derive(Debug, Clone)]
pub struct ElfLibrary {
    /// Nama berkas library (tanpa path).
    pub nama: String,
    /// Path berkas library (untuk membaca instruksi saat codegen).
    pub path: Option<std::path::PathBuf>,
    /// Arch ELF (mis. "ARM", "AArch64", "x86_64").
    pub arch: String,
    /// Alamat dasar tempat library dimuat dalam ruang alamat host.
    pub base_addr: u64,
    /// Data segment yang telah dimuat ke memori host.
    /// Indeks = alamat_virtual - base_addr.
    pub memori: Vec<u8>,
    /// Informasi segment PT_LOAD.
    pub segmen: Vec<SegmentInfo>,
    /// Simbol yang diekspor (nama -> alamat virtual, relatif base_addr).
    pub simbol: HashMap<String, u64>,
    /// Entri poin library (alamat virtual).
    pub entri: u64,
}

impl ElfLibrary {
    /// Muat berkas ELF dari `path`, uraikan header, dan muat segment PT_LOAD
    /// ke memori host.
    ///
    /// Segment PT_LOAD disalin ke `memori` dengan indeks =
    /// `alamat_virtual - base_addr`. Simbol disimpan sebagai alamat virtual
    /// (relatif base_addr). Gunakan `vaddr_to_host()` untuk mengonversi alamat
    /// virtual ke indeks memori host.
    pub fn muat<P: AsRef<Path>>(path: P) -> JniResult<Self> {
        let berkas = std::fs::read(path.as_ref())
            .map_err(|e| JniError::ElfLoad(format!("tidak dapat membaca berkas: {e}")))?;
        let elf = goblin::elf::Elf::parse(&berkas)
            .map_err(|e| JniError::ElfLoad(format!("gagal uraikan ELF: {e}")))?;

        let arch = match elf.header.e_machine {
            goblin::elf::header::EM_ARM => "ARM".to_string(),
            goblin::elf::header::EM_AARCH64 => "AArch64".to_string(),
            goblin::elf::header::EM_X86_64 => "x86_64".to_string(),
            _ => "tidak diketahui".to_string(),
        };

        // Kumpulkan segment PT_LOAD dan hitung alamat dasar (minimum vaddr).
        let load_segs: Vec<&_> = elf
            .program_headers
            .iter()
            .filter(|seg| seg.p_type == goblin::elf::program_header::PT_LOAD)
            .collect();

        if load_segs.is_empty() {
            return Err(JniError::ElfLoad(
                "tidak ada segment PT_LOAD dalam berkas ELF".to_string(),
            ));
        }

        let base_addr = load_segs.iter().map(|s| s.p_vaddr).min().unwrap_or(0);

        // Hitung ukuran memori yang dibutuhkan.
        let max_end = load_segs
            .iter()
            .map(|s| s.p_vaddr + s.p_memsz)
            .max()
            .unwrap_or(base_addr);
        let mem_size = (max_end - base_addr) as usize;

        let mut memori = vec![0u8; mem_size];
        let mut segmen = Vec::new();

        for seg in &load_segs {
            let host_offset = (seg.p_vaddr - base_addr) as usize;
            let filesz = seg.p_filesz as usize;
            if host_offset + filesz <= memori.len() {
                memori[host_offset..host_offset + filesz]
                    .copy_from_slice(&berkas[seg.p_offset as usize..][..filesz]);
            }
            // Bisa diisi dengan nol untuk memsz > filesz (BSS) — sudah nol
            // karena memori diinisialisasi dengan nol.

            segmen.push(SegmentInfo {
                vaddr: seg.p_vaddr,
                memsz: seg.p_memsz,
                filesz: seg.p_filesz,
                offset: seg.p_offset,
                flags: seg.p_flags,
            });
        }

        let mut simbol = HashMap::new();
        for sym in &elf.dynsyms {
            let nama = elf.dynstrtab.get_at(sym.st_name).unwrap_or("");
            if nama.is_empty() {
                continue;
            }
            simbol.insert(nama.to_string(), sym.st_value);
        }
        for sym in &elf.syms {
            let nama = elf.strtab.get_at(sym.st_name).unwrap_or("");
            if nama.is_empty() {
                continue;
            }
            simbol.insert(nama.to_string(), sym.st_value);
        }

        let nama = path
            .as_ref()
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("tidak diketahui")
            .to_string();

        Ok(Self {
            nama,
            path: Some(path.as_ref().to_path_buf()),
            arch,
            base_addr,
            memori,
            segmen,
            simbol,
            entri: elf.header.e_entry,
        })
    }

    /// Konversi alamat virtual ELF ke indeks memori host (`memori`).
    /// Mengembalikan `None` bila alamat di luar jangkauan segment yang dimuat.
    pub fn vaddr_to_host(&self, vaddr: u64) -> Option<usize> {
        if vaddr < self.base_addr {
            return None;
        }
        let offset = (vaddr - self.base_addr) as usize;
        if offset < self.memori.len() {
            return Some(offset);
        }
        None
    }

    /// Cari alamat virtual simbol berdasarkan nama.
    pub fn cari_simbol(&self, nama: &str) -> Option<u64> {
        self.simbol.get(nama).copied()
    }
}
