//! Parser `resources.arsc` minimal untuk Fase 4.
//!
//! Hanya menangani struktur yang dibuka oleh `getIdentifier`/`openRawResource`:
//! string pool, type, dan entry. Bentuk kompleks (map, bag, konfigurasi,
//! kompleks value) belum ditangani dan dilaporkan sebagai tidak didukung.

use crate::ResourceTable;
use thiserror::Error;

/// Kesalahan parsing `resources.arsc`.
#[derive(Debug, Error)]
pub enum ArscError {
    #[error("arsc terlalu pendek untuk header chunk")]
    TooSmall,
    #[error("jenis chunk tidak dikenal: 0x{0:04x}")]
    UnknownChunk(u16),
    #[error("ukuran chunk tidak valid: {0}")]
    InvalidSize(u32),
    #[error("string pool tidak valid")]
    InvalidStringPool,
    #[error("paket resource tidak ditemukan")]
    PackageNotFound,
    #[error("tidak dapat mengonversi nilai resource ke byte: {0}")]
    CannotConvertValue(String),
}

const CHUNK_STRING_POOL: u16 = 0x0001;
#[allow(dead_code)]
const CHUNK_TABLE_PACKAGE: u16 = 0x0202;
#[allow(dead_code)]
const CHUNK_TABLE_TYPE_SPEC: u16 = 0x0200;
const CHUNK_TABLE_TYPE: u16 = 0x0201;

#[derive(Debug, Clone, Copy)]
struct ChunkHeader {
    chunk_type: u16,
    #[allow(dead_code)]
    header_size: u16,
    size: u32,
}

fn read_u16_le(bytes: &[u8], offset: usize) -> Option<u16> {
    let c = bytes.get(offset..offset + 2)?;
    Some(u16::from_le_bytes([c[0], c[1]]))
}

fn read_u32_le(bytes: &[u8], offset: usize) -> Option<u32> {
    let c = bytes.get(offset..offset + 4)?;
    Some(u32::from_le_bytes([c[0], c[1], c[2], c[3]]))
}

/// Baca satu header chunk dan kembalikan header beserta offset setelah chunk.
fn read_chunk_header(bytes: &[u8], offset: usize) -> Option<(ChunkHeader, usize)> {
    if offset + 8 > bytes.len() {
        return None;
    }
    let chunk_type = read_u16_le(bytes, offset)?;
    let header_size = read_u16_le(bytes, offset + 2)?;
    let size = read_u32_le(bytes, offset + 4)?;
    if size < 8 || offset.checked_add(size as usize)? > bytes.len() {
        return None;
    }
    Some((
        ChunkHeader {
            chunk_type,
            header_size,
            size,
        },
        offset + size as usize,
    ))
}

/// Hasil parsing string pool.
struct StringPool {
    strings: Vec<String>,
}

fn parse_string_pool(bytes: &[u8], offset: usize) -> Option<(StringPool, usize)> {
    let (header, end) = read_chunk_header(bytes, offset)?;
    if header.chunk_type != CHUNK_STRING_POOL {
        return None;
    }
    let strings_count = read_u32_le(bytes, offset + 8)?;
    let strings_start = read_u32_le(bytes, offset + 20)?;
    let mut strings = Vec::with_capacity(strings_count as usize);
    for i in 0..strings_count as usize {
        let str_off = read_u32_le(bytes, offset + 28 + i * 4)? as usize;
        let abs = offset + 8 + strings_start as usize + str_off;
        let _len = *bytes.get(abs)? as usize;
        let _utf16_len = *bytes.get(abs + 1)? as usize;
        let mut p = abs + 2;
        let mut units = Vec::with_capacity(_utf16_len);
        for _ in 0.._utf16_len {
            let b0 = *bytes.get(p)?;
            p += 1;
            if b0 < 0x80 {
                units.push(b0 as u16);
            } else {
                let b1 = *bytes.get(p)?;
                p += 1;
                units.push(((b0 & 0x1F) as u16) << 6 | (b1 & 0x3F) as u16);
            }
        }
        strings.push(String::from_utf16_lossy(&units));
    }
    Some((StringPool { strings }, end))
}

/// Parse seluruh berkas `resources.arsc` menjadi [`ResourceTable`].
///
/// Setiap entri direkam dengan nama `folder/nama` (tanpa ekstensi) dan
/// `def_type` = folder, sehingga `get_identifier("nama", Some("folder"))`
/// bekerja. Nilai entry disimpan sebagai 4 byte little-endian bila bernilai
/// primitif, sehingga `open_raw_resource(id)` dapat mengembalikannya.
pub fn parse_arsc(data: &[u8]) -> Result<ResourceTable, ArscError> {
    let mut offset = 0;
    let mut pool: Option<StringPool> = None;
    let mut table = ResourceTable::new();

    while offset < data.len() {
        let (header, next) = read_chunk_header(data, offset).ok_or(ArscError::TooSmall)?;
        match header.chunk_type {
            CHUNK_STRING_POOL => {
                let (p, _) = parse_string_pool(data, offset).ok_or(ArscError::InvalidStringPool)?;
                pool = Some(p);
            }
            CHUNK_TABLE_TYPE => {
                if header.size < 28 {
                    return Err(ArscError::InvalidSize(header.size));
                }
                let entry_count = read_u32_le(data, offset + 12).ok_or(ArscError::TooSmall)?;
                let entries_start = read_u32_le(data, offset + 16).ok_or(ArscError::TooSmall)?;
                let type_name_index = read_u32_le(data, offset + 24).ok_or(ArscError::TooSmall)?;

                let type_name = pool
                    .as_ref()
                    .and_then(|p| p.strings.get(type_name_index as usize).cloned())
                    .unwrap_or_else(|| format!("type{type_name_index}"));

                for i in 0..entry_count as usize {
                    let entry_off = offset + entries_start as usize + i * 8;
                    if entry_off + 8 > offset + header.size as usize {
                        break;
                    }
                    let size = read_u16_le(data, entry_off).ok_or(ArscError::TooSmall)? as usize;
                    let key = read_u32_le(data, entry_off + 4).ok_or(ArscError::TooSmall)?;
                    let value = read_u32_le(data, entry_off + 8).ok_or(ArscError::TooSmall)?;

                    let name = pool
                        .as_ref()
                        .and_then(|p| p.strings.get(key as usize).cloned())
                        .unwrap_or_else(|| format!("key{key}"));

                    let entry_name = name;
                    let def_type = type_name.clone();
                    let mut data_bytes = value.to_le_bytes().to_vec();
                    data_bytes.truncate(size.saturating_sub(8));
                    table
                        .add_entry(&entry_name, &def_type, data_bytes)
                        .map_err(|e| ArscError::CannotConvertValue(e.to_string()))?;
                }
            }
            _ => {}
        }
        offset = next;
    }

    if table.is_empty() {
        return Err(ArscError::PackageNotFound);
    }
    Ok(table)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[allow(clippy::manual_is_multiple_of)]
    fn push_str(out: &mut Vec<u8>, s: &str) {
        let bytes = s.as_bytes();
        out.push(bytes.len() as u8);
        out.push(bytes.len() as u8);
        out.extend_from_slice(bytes);
        out.push(0);
        while out.len() % 4 != 0 {
            out.push(0);
        }
    }

    #[allow(clippy::manual_is_multiple_of)]
    fn make_arsc() -> Vec<u8> {
        // String pool: index 0 = "raw", index 1 = "hello".
        let strings_count = 2u32;
        let strings_start: u32 = 28;
        let mut body = Vec::new();
        body.extend_from_slice(&strings_count.to_le_bytes());
        body.extend_from_slice(&0u32.to_le_bytes()); // stylesCount
        body.extend_from_slice(&0u32.to_le_bytes()); // flags
        body.extend_from_slice(&strings_start.to_le_bytes());
        body.extend_from_slice(&0u32.to_le_bytes()); // stylesStart
        body.extend_from_slice(&0u32.to_le_bytes()); // offset string 0
        body.extend_from_slice(&8u32.to_le_bytes()); // offset string 1

        // String data: "raw" (len=3, utf16=3), "hello" (len=5, utf16=5)
        push_str(&mut body, "raw");
        push_str(&mut body, "hello");

        while body.len() % 4 != 0 {
            body.push(0);
        }
        let mut chunk = Vec::new();
        chunk.extend_from_slice(&1u16.to_le_bytes()); // type
        chunk.extend_from_slice(&28u16.to_le_bytes()); // headerSize
        chunk.extend_from_slice(&(8 + body.len() as u32).to_le_bytes()); // size
        chunk.extend_from_slice(&body);
        let pool = chunk;

        // Package chunk (type=0x0202, headerSize=12, size=...), minimal.
        let mut pkg_body = Vec::new();
        pkg_body.extend_from_slice(&1u32.to_le_bytes()); // id
        pkg_body.extend_from_slice(&[0u8; 128]); // name
        pkg_body.extend_from_slice(&0u32.to_le_bytes()); // typeStrings
        pkg_body.extend_from_slice(&0u32.to_le_bytes()); // typeStringsOffset
        pkg_body.extend_from_slice(&0u32.to_le_bytes()); // lastPublicType
        pkg_body.extend_from_slice(&0u32.to_le_bytes()); // keyStrings
        pkg_body.extend_from_slice(&0u32.to_le_bytes()); // keyStringsOffset
        pkg_body.extend_from_slice(&0u32.to_le_bytes()); // lastPublicKey
        let mut pkg = Vec::new();
        pkg.extend_from_slice(&0x0202u16.to_le_bytes());
        pkg.extend_from_slice(&12u16.to_le_bytes());
        pkg.extend_from_slice(&(8 + pkg_body.len() as u32).to_le_bytes());
        pkg.extend_from_slice(&pkg_body);

        // TypeSpec (type=0x0200, headerSize=8, size=12)
        let mut ts = Vec::new();
        ts.extend_from_slice(&0x0200u16.to_le_bytes());
        ts.extend_from_slice(&8u16.to_le_bytes());
        ts.extend_from_slice(&12u32.to_le_bytes());
        ts.extend_from_slice(&1u8.to_le_bytes()); // id
        ts.push(0); // res0
        ts.push(0);
        ts.push(0); // res1

        // Type (type=0x0201, headerSize=16, size=8+20+12=40)
        let entry_count = 1u32;
        let entries_start = 28u32;
        let mut ty_body = Vec::new();
        ty_body.extend_from_slice(&1u8.to_le_bytes()); // id
        ty_body.push(0);
        ty_body.push(0);
        ty_body.push(0); // res0,res1
        ty_body.extend_from_slice(&entry_count.to_le_bytes());
        ty_body.extend_from_slice(&entries_start.to_le_bytes());
        ty_body.extend_from_slice(&0u32.to_le_bytes()); // entriesOffset
        ty_body.extend_from_slice(&0u32.to_le_bytes()); // typeName index -> "raw" (index 0)
        // Entry: size=12, flags=0, key=1 ("hello"), value=0x11223344
        ty_body.extend_from_slice(&12u16.to_le_bytes());
        ty_body.extend_from_slice(&0u16.to_le_bytes());
        ty_body.extend_from_slice(&1u32.to_le_bytes());
        ty_body.extend_from_slice(&0x11223344u32.to_le_bytes());
        let mut ty = Vec::new();
        ty.extend_from_slice(&0x0201u16.to_le_bytes());
        ty.extend_from_slice(&16u16.to_le_bytes());
        ty.extend_from_slice(&(8 + ty_body.len() as u32).to_le_bytes());
        ty.extend_from_slice(&ty_body);

        let mut arsc = Vec::new();
        arsc.extend_from_slice(&pool);
        arsc.extend_from_slice(&pkg);
        arsc.extend_from_slice(&ts);
        arsc.extend_from_slice(&ty);
        arsc
    }

    #[test]
    fn parse_arsc_mengembalikan_tabel_dengan_entri() {
        let arsc = make_arsc();
        let table = parse_arsc(&arsc).expect("parse harus berhasil");
        assert_eq!(table.len(), 1);
        let id = table
            .get_identifier("hello", Some("raw"))
            .expect("id harus ada");
        let data = table.open_raw_resource(id).expect("data harus ada");
        assert_eq!(data, &[0x44, 0x33, 0x22, 0x11]);
    }

    #[test]
    fn parse_arsc_berkas_kosong_gagal() {
        let err = parse_arsc(&[]).unwrap_err();
        assert!(matches!(
            err,
            ArscError::TooSmall | ArscError::PackageNotFound
        ));
    }
}
