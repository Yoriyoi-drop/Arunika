//! Dekoder instruksi ARM64 (AArch64) untuk translasi ISA.
//!
//! Modul ini hanya mendekode instruksi ARM64 menjadi kategori dan bidang
//! yang relevan. Tidak ada eksekusi atau terjemahan kode ke host — itu
//! dilakukan fase lanjut. Semua operasi bersifat read-only terhadap buffer
//! instruksi, aman untuk dijalankan pada input tidak tepercaya.

/// Kategori instruksi ARM64 yang dapat didekode.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Arm64OpCategory {
    /// Instruksi cabang (B, BL, B.cond, CBZ, CBNZ, TBZ, TBNZ, RET)
    Branch,
    /// Instruksi muat/simpan (LDR, STR, LDUR, STUR, LDP, STP, dll)
    LoadStore,
    /// Instruksi pemrosesan data integer (ADD, SUB, AND, ORR, EOR, MOV, dll)
    DataProcessing,
    /// Instruksi pemrosesan data floating point (FADD, FSUB, FMUL, FDIV, FMOV, FCMP, dll)
    FloatProcessing,
    /// Instruksi sistem (SVC, HLT, WFI, MSR, MRS, dll)
    System,
    /// Instruksi yang belum diklasifikasikan (perlu translasi lanjut)
    Unknown,
}

/// Hasil dekode satu instruksi ARM64.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Arm64Instruction {
    /// Kode mesin mentah (4 byte, little-endian).
    pub raw: u32,
    /// Kategori instruksi.
    pub kategori: Arm64OpCategory,
    /// Apakah instruksi bisa mengubah alur eksekusi (cabang, return, sistem).
    pub mengubah_alur: bool,
    /// Apakah instruksi mengakses memori (muat/simpan).
    pub mengakses_memori: bool,
}

impl Arm64Instruction {
    /// Buat instruksi dari empat byte little-endian.
    pub fn dari_byte(le_bytes: [u8; 4]) -> Self {
        let raw = u32::from_le_bytes(le_bytes);
        Self::dari_raw(raw)
    }

    /// Dekode instruksi dari nilai u32 mentah.
    pub fn dari_raw(raw: u32) -> Self {
        let kategori = if Self::is_float_processing(raw) {
            Arm64OpCategory::FloatProcessing
        } else if Self::is_branch(raw) {
            Arm64OpCategory::Branch
        } else if Self::is_load_store(raw) {
            Arm64OpCategory::LoadStore
        } else if Self::is_system(raw) {
            Arm64OpCategory::System
        } else if Self::is_data_processing(raw) {
            Arm64OpCategory::DataProcessing
        } else {
            Arm64OpCategory::Unknown
        };

        let mengubah_alur = matches!(kategori, Arm64OpCategory::Branch | Arm64OpCategory::System);
        let mengakses_memori = matches!(kategori, Arm64OpCategory::LoadStore);

        Self {
            raw,
            kategori,
            mengubah_alur,
            mengakses_memori,
        }
    }

    /// Apakah instruksi adalah cabang (B, BL, B.cond, CBZ, CBNZ, TBZ, TBNZ).
    fn is_branch(raw: u32) -> bool {
        // B imm26: bits [31:26] = 000101
        // BL imm26: bits [31:26] = 100101
        let top6 = (raw >> 26) & 0x3F;
        if top6 == 0x05 || top6 == 0x25 {
            return true;
        }
        // B.cond: bits [31:24] = 01010100
        // CBZ: bits [31:24] = 10110100
        // CBNZ: bits [31:24] = 10110101
        // TBZ: bits [31:24] = 00110100
        // TBNZ: bits [31:24] = 00110101
        let top8 = (raw >> 24) & 0xFF;
        top8 == 0x54 || top8 == 0xB4 || top8 == 0xB5 || top8 == 0x34 || top8 == 0x35
    }

    /// Apakah instruksi adalah muat/simpan (LDR, STR, LDUR, STUR, LDP, STP).
    fn is_load_store(raw: u32) -> bool {
        // LDR/STR immediate: bit[31]=sf, bit[30]=0, bit[29]=0, bit[28]=1
        // nibble [31:28] = sf001 → 0x9 (64-bit) or 0x1 (32-bit)
        // LDUR/STUR: bit[31]=sf, bit[30]=0, bit[29]=1
        // nibble [31:28] = sf01x → 0xA-0xB (64-bit) or 0x2-0x3 (32-bit)
        let nibble = (raw >> 28) & 0xF;
        matches!(nibble, 0x1 | 0x2 | 0x3 | 0x9 | 0xA | 0xB)
    }

    /// Apakah instruksi adalah sistem (SVC, HLT, RET, MRS, MSR).
    fn is_system(raw: u32) -> bool {
        // SVC: bits [31:24] = 11010000 = 0xD4
        // HLT: bits [31:24] = 11010101 = 0xD5
        // MRS/MSR: bits [31:24] = 11010101 = 0xD5
        // RET: bits [31:25] = 1101011 = 0x6B
        if (raw >> 24) & 0xFF == 0xD4 {
            return true;
        }
        if (raw >> 24) & 0xFF == 0xD5 {
            return true;
        }
        if (raw >> 25) & 0x7F == 0x6B {
            return true;
        }
        false
    }

    /// Apakah instruksi adalah pemrosesan data (ADD, SUB, AND, ORR, EOR, MOV).
    fn is_data_processing(raw: u32) -> bool {
        // Data processing integer: bit[30]=0 && bit[29]=0 && bit[28]=0
        // nibble [31:28] = sf000 → 0x0 (32-bit) or 0x8 (64-bit)
        let nibble = (raw >> 28) & 0xF;
        (nibble & 0x7) == 0x0
    }

    /// Apakah instruksi adalah pemrosesan data floating point scalar (FADD, FSUB, FMUL, FDIV).
    ///
    /// Encoding ARM64 scalar FP data processing:
    ///   bit[31] = sf (0=single, 1=double)
    ///   bit[30:29] = opc (00=add, 01=sub, 10=mul, 11=div)
    ///   bit[23] = 1 (FP type indicator)
    ///   bit[22:21] = 10 (scalar data processing)
    fn is_float_processing(raw: u32) -> bool {
        (raw >> 23) & 1 == 1 && (raw >> 21) & 3 == 2
    }

    /// Ekstrak register tujuan (Rd) dari instruksi data processing / load-store.
    /// Bit [4:0] untuk sebagian besar format ARM64.
    pub fn rd(&self) -> u32 {
        self.raw & 0x1F
    }

    /// Ekstrak register sumber pertama (Rn). Bit [9:5].
    pub fn rn(&self) -> u32 {
        (self.raw >> 5) & 0x1F
    }

    /// Ekstrak register sumber kedua (Rm). Bit [20:16].
    pub fn rm(&self) -> u32 {
        (self.raw >> 16) & 0x1F
    }

    /// Ekstrak offset immediate 12-bit untuk load/store. Bit [21:10].
    pub fn imm12(&self) -> u32 {
        (self.raw >> 10) & 0xFFF
    }

    /// Apakah instruksi adalah RET (return dari fungsi).
    pub fn is_ret(&self) -> bool {
        // RET: bits [31:25] = 1101011 = 0x6B
        (self.raw >> 25) & 0x7F == 0x6B
    }

    /// Apakah instruksi adalah SVC (system call).
    pub fn is_svc(&self) -> bool {
        // SVC: bits [31:24] = 11010000 = 0xD4
        (self.raw >> 24) & 0xFF == 0xD4
    }

    /// Ekstrak bit sf (precision): 0 = single (32-bit), 1 = double (64-bit).
    pub fn sf(&self) -> bool {
        (self.raw >> 31) & 1 == 1
    }

    /// Ekstrak field opc untuk instruksi floating point: 00=add, 01=sub, 10=mul, 11=div.
    pub fn fopc(&self) -> u32 {
        (self.raw >> 29) & 3
    }

    /// Apakah instruksi adalah FADD (floating point add).
    pub fn is_fadd(&self) -> bool {
        Arm64Instruction::is_float_processing(self.raw) && self.fopc() == 0
    }

    /// Apakah instruksi adalah FSUB (floating point subtract).
    pub fn is_fsub(&self) -> bool {
        Arm64Instruction::is_float_processing(self.raw) && self.fopc() == 1
    }

    /// Apakah instruksi adalah FMUL (floating point multiply).
    pub fn is_fmul(&self) -> bool {
        Arm64Instruction::is_float_processing(self.raw) && self.fopc() == 2
    }

    /// Apakah instruksi adalah FDIV (floating point divide).
    pub fn is_fdiv(&self) -> bool {
        Arm64Instruction::is_float_processing(self.raw) && self.fopc() == 3
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decode_ret() {
        // RET X0 = 0xD65F0000
        let inst = Arm64Instruction::dari_raw(0xD65F0000);
        assert_eq!(inst.kategori, Arm64OpCategory::System);
        assert!(inst.mengubah_alur);
        assert!(!inst.mengakses_memori);
        assert!(inst.is_ret());
    }

    #[test]
    fn decode_svc() {
        // SVC #0 = 0xD4000000
        let inst = Arm64Instruction::dari_raw(0xD4000000);
        assert_eq!(inst.kategori, Arm64OpCategory::System);
        assert!(inst.mengubah_alur);
        assert!(inst.is_svc());
    }

    #[test]
    fn decode_branch() {
        // B #imm26 = 0x14000004 (forward 16 bytes)
        let inst = Arm64Instruction::dari_raw(0x14000004);
        assert_eq!(inst.kategori, Arm64OpCategory::Branch);
        assert!(inst.mengubah_alur);
        assert!(!inst.mengakses_memori);
    }

    #[test]
    fn decode_load_store() {
        // LDR X0, [X1, #0] = 0x90000020
        let inst = Arm64Instruction::dari_raw(0x90000020);
        assert_eq!(inst.kategori, Arm64OpCategory::LoadStore);
        assert!(!inst.mengubah_alur);
        assert!(inst.mengakses_memori);
    }

    #[test]
    fn decode_data_processing() {
        // ADD X0, X1, X2 = 0x8B010000
        let inst = Arm64Instruction::dari_raw(0x8B010000);
        assert_eq!(inst.kategori, Arm64OpCategory::DataProcessing);
        assert!(!inst.mengubah_alur);
        assert!(!inst.mengakses_memori);
    }

    #[test]
    fn decode_float_add_double() {
        // FADD D0, D1, D2 = sf=1, opc=00, type=1, scalar=10, Rm=2, Rn=1, Rd=0
        // raw = 0x80C20020
        let inst = Arm64Instruction::dari_raw(0x80C20020);
        assert_eq!(inst.kategori, Arm64OpCategory::FloatProcessing);
        assert!(inst.sf());
        assert!(inst.is_fadd());
        assert!(!inst.is_fsub());
        assert!(!inst.is_fmul());
        assert!(!inst.is_fdiv());
    }

    #[test]
    fn decode_float_sub_double() {
        // FSUB D0, D1, D2 = sf=1, opc=01, type=1, scalar=10, Rm=2, Rn=1, Rd=0
        // raw = 0xA0C20020
        let inst = Arm64Instruction::dari_raw(0xA0C20020);
        assert_eq!(inst.kategori, Arm64OpCategory::FloatProcessing);
        assert!(inst.sf());
        assert!(inst.is_fsub());
    }

    #[test]
    fn decode_float_mul_double() {
        // FMUL D0, D1, D2 = sf=1, opc=10, type=1, scalar=10, Rm=2, Rn=1, Rd=0
        // raw = 0xC0C20020
        let inst = Arm64Instruction::dari_raw(0xC0C20020);
        assert_eq!(inst.kategori, Arm64OpCategory::FloatProcessing);
        assert!(inst.sf());
        assert!(inst.is_fmul());
    }

    #[test]
    fn decode_float_div_double() {
        // FDIV D0, D1, D2 = sf=1, opc=11, type=1, scalar=10, Rm=2, Rn=1, Rd=0
        // raw = 0xE0C20020
        let inst = Arm64Instruction::dari_raw(0xE0C20020);
        assert_eq!(inst.kategori, Arm64OpCategory::FloatProcessing);
        assert!(inst.sf());
        assert!(inst.is_fdiv());
    }

    #[test]
    fn decode_float_add_single() {
        // FADD S0, S1, S2 = sf=0, opc=00, type=1, scalar=10, Rm=2, Rn=1, Rd=0
        // raw = 0x00C20020
        let inst = Arm64Instruction::dari_raw(0x00C20020);
        assert_eq!(inst.kategori, Arm64OpCategory::FloatProcessing);
        assert!(!inst.sf());
        assert!(inst.is_fadd());
    }

    #[test]
    fn decode_from_bytes_little_endian() {
        // RET X0 bytes little-endian: 00 00 5F D6
        let inst = Arm64Instruction::dari_byte([0x00, 0x00, 0x5F, 0xD6]);
        assert!(inst.is_ret());
    }

    #[test]
    fn unknown_instruction() {
        let inst = Arm64Instruction::dari_raw(0xDEADBEEF);
        assert_eq!(inst.kategori, Arm64OpCategory::Unknown);
    }

    #[test]
    fn imm12_extraction() {
        // LDR with imm12, just check imm12 extraction works
        let inst = Arm64Instruction::dari_raw(0x90000020);
        let _ = inst.imm12();
    }
}
