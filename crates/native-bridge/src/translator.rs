//! Terjemah instruksi ARM64 ke representasi menengah (IR).
//!
//! Modul ini menerjemahkan instruksi ARM64 yang telah didekode ke dalam IR
//! yang independen dari arsitektur. IR ini kemudian dapat diturunkan ke kode
//! host (x86_64, aarch64) dalam fase lanjut.
//!
//! Saat ini hanya menterjemahkan struktur instruksi, tidak menghasilkan kode
//! mesin. Eksekusi kode native asli belum diimplementasikan.

use crate::JniResult;
use crate::arm64::{Arm64Instruction, Arm64OpCategory};

/// Operasi IR yang independen dari arsitektur host.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IrOp {
    /// Tidak melakukan apa-apa (placeholder untuk instruksi yang tidak
    /// dapat diterjemahkan).
    Nop,
    /// Pindahkan nilai integer dari sumber ke tujuan.
    Mov { tujuan: IrReg, sumber: IrOperand },
    /// Pindahkan nilai floating point dari sumber ke tujuan.
    FMov { tujuan: IrReg, sumber: IrOperand },
    /// Tambahkan dua operand integer.
    Add {
        tujuan: IrReg,
        kiri: IrOperand,
        kanan: IrOperand,
    },
    /// Kurangkan dua operand integer.
    Sub {
        tujuan: IrReg,
        kiri: IrOperand,
        kanan: IrOperand,
    },
    /// Tambahkan dua operand floating point.
    FAdd {
        tujuan: IrReg,
        kiri: IrOperand,
        kanan: IrOperand,
    },
    /// Kurangkan dua operand floating point.
    FSub {
        tujuan: IrReg,
        kiri: IrOperand,
        kanan: IrOperand,
    },
    /// Kalikan dua operand floating point.
    FMul {
        tujuan: IrReg,
        kiri: IrOperand,
        kanan: IrOperand,
    },
    /// Bagi dua operand floating point.
    FDiv {
        tujuan: IrReg,
        kiri: IrOperand,
        kanan: IrOperand,
    },
    /// Bandingkan dua operand floating point (setel flag kondisi).
    FCmp { kiri: IrOperand, kanan: IrOperand },
    /// Panggil fungsi.
    Call { alamat: u64 },
    /// Kembali dari fungsi.
    Ret,
    /// Lompat tanpa syarat ke label.
    Jmp { label: String },
    /// Lompat bersyarat ke label.
    JmpCond { kondisi: IrCondition, label: String },
    /// Label untuk tujuan lompat.
    Label { nama: String },
    /// Panggil sistem (syscall) — hanya diizinkan dalam sandbox.
    Syscall { nomor: IrOperand },
    /// Tulis nilai ke alamat memori (STR / store register).
    /// `alamat` adalah register base, `offset` adalah immediate ditambahkan.
    StoreMem {
        alamat: IrOperand,
        nilai: IrOperand,
        offset: i64,
    },
    /// Muat nilai dari alamat memori ke register (LDR / load register).
    /// `alamat` adalah register base, `offset` adalah immediate ditambahkan.
    LoadMem {
        tujuan: IrReg,
        alamat: IrOperand,
        offset: i64,
    },
}

/// Register dalam IR (virtual register, akan dialokasikan ke register host).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct IrReg(pub u32);

/// Operand dalam IR: register atau immediate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IrOperand {
    Reg(IrReg),
    Imm(i64),
}

/// Kondisi cabang dalam IR.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IrCondition {
    Eq,     // sama
    Ne,     // tidak sama
    Lt,     // kurang dari
    Gt,     // lebih dari
    Le,     // kurang dari atau sama
    Ge,     // lebih dari atau sama
    Always, // selalu
}

/// Satu blok dasar dalam IR: urutan instruksi tanpa lompat masuk tengah.
#[derive(Debug, Clone, Default)]
pub struct IrBasicBlock {
    pub label: String,
    pub ops: Vec<IrOp>,
}

/// Fungsi dalam IR: kumpulan blok dasar.
#[derive(Debug, Clone, Default)]
pub struct IrFunction {
    pub nama: String,
    pub blok: Vec<IrBasicBlock>,
    pub entri: Option<String>, // label blok entri
}

/// Hasil terjemahan: kumpulan fungsi IR.
#[derive(Debug, Clone, Default)]
pub struct IrModule {
    pub fungsi: Vec<IrFunction>,
}

/// Terjemahkan instruksi ARM64 tunggal ke IR.
///
/// `alamat` adalah alamat virtual instruksi dalam library ELF.
/// `simbol` adalah nama simbol bila instruksi adalah awal fungsi.
pub fn terjemahkan_instruksi(
    inst: &Arm64Instruction,
    alamat: u64,
    simbol: Option<&str>,
) -> JniResult<Vec<IrOp>> {
    // MOVZ Xd, #imm16, LSL #0 (kategori Unknown karena nibble[31:28]=0x5).
    // nibble[31:28]=0x5 dan opc=bit[30:29]=10 (MOVZ).
    if (inst.raw & 0xF0000000) == 0x50000000 && ((inst.raw >> 29) & 3) == 2 {
        let imm16 = (inst.raw >> 5) & 0xFFFF;
        return Ok(vec![IrOp::Mov {
            tujuan: IrReg(inst.rd()),
            sumber: IrOperand::Imm(imm16 as i64),
        }]);
    }

    match inst.kategori {
        Arm64OpCategory::System => {
            if inst.is_ret() {
                Ok(vec![IrOp::Ret])
            } else if inst.is_svc() {
                Ok(vec![IrOp::Syscall {
                    nomor: IrOperand::Imm(0), // SVC #imm, akan diurai lebih lanjut
                }])
            } else {
                // Sistem lainnya (HLT, MRS, MSR): abaikan sebagai no-op
                Ok(vec![IrOp::Nop])
            }
        }
        Arm64OpCategory::Branch => {
            // Cabang: buat label dan lompat
            let label = simbol
                .map(|s| format!("{s}_{alamat:x}"))
                .unwrap_or_else(|| format!("blok_{alamat:x}"));
            Ok(vec![
                IrOp::Label {
                    nama: label.clone(),
                },
                IrOp::Jmp { label },
            ])
        }
        Arm64OpCategory::LoadStore => {
            // bit[22] = 1 → STR (simpan register ke memori)
            // bit[22] = 0 → LDR (muat memori ke register)
            let is_store = (inst.raw >> 22) & 1 == 1;
            let alamat_reg = IrReg(inst.rn());
            let nilai_reg = IrReg(inst.rd());
            let offset = inst.imm12() as i64;

            if is_store {
                // STR Xd, [Xn, #imm12]: *[Xn + imm12] = Xd
                Ok(vec![IrOp::StoreMem {
                    alamat: IrOperand::Reg(alamat_reg),
                    nilai: IrOperand::Reg(nilai_reg),
                    offset,
                }])
            } else {
                // LDR Xd, [Xn, #imm12]: Xd = *[Xn + imm12]
                Ok(vec![IrOp::LoadMem {
                    tujuan: nilai_reg,
                    alamat: IrOperand::Reg(alamat_reg),
                    offset,
                }])
            }
        }
        Arm64OpCategory::DataProcessing => {
            // Pemrosesan data integer lainnya: model sebagai ADD generik.
            Ok(vec![IrOp::Add {
                tujuan: IrReg(inst.rd()),
                kiri: IrOperand::Reg(IrReg(inst.rn())),
                kanan: IrOperand::Reg(IrReg(inst.rm())),
            }])
        }
        Arm64OpCategory::FloatProcessing => {
            // Pemrosesan data floating point scalar.
            let tujuan = IrReg(inst.rd());
            let kiri = IrOperand::Reg(IrReg(inst.rn()));
            let kanan = IrOperand::Reg(IrReg(inst.rm()));
            if inst.is_fadd() {
                Ok(vec![IrOp::FAdd {
                    tujuan,
                    kiri,
                    kanan,
                }])
            } else if inst.is_fsub() {
                Ok(vec![IrOp::FSub {
                    tujuan,
                    kiri,
                    kanan,
                }])
            } else if inst.is_fmul() {
                Ok(vec![IrOp::FMul {
                    tujuan,
                    kiri,
                    kanan,
                }])
            } else if inst.is_fdiv() {
                Ok(vec![IrOp::FDiv {
                    tujuan,
                    kiri,
                    kanan,
                }])
            } else {
                // FP instruksi lain (FMOV, FCMP, dll): model sebagai FMov generik
                Ok(vec![IrOp::FMov {
                    tujuan,
                    sumber: kanan,
                }])
            }
        }
        Arm64OpCategory::Unknown => {
            // Instruksi tidak diketahui: no-op dengan catatan
            Ok(vec![IrOp::Nop])
        }
    }
}

/// Terjemahkan urutan instruksi ARM64 ke IR module.
///
/// `instruksi` adalah vektor pasangan (alamat, instruksi). `simbol` adalah
/// peta alamat ke nama simbol.
pub fn terjemahkan_urutan(
    instruksi: &[(u64, Arm64Instruction)],
    simbol: &std::collections::HashMap<u64, String>,
) -> IrModule {
    let mut fungsi = IrFunction {
        nama: "terjemahan".to_string(),
        blok: Vec::new(),
        entri: None,
    };

    let mut blok_saat_ini = IrBasicBlock {
        label: "blok_0".to_string(),
        ops: Vec::new(),
    };

    let mut blok_index = 0u32;

    for (alamat, inst) in instruksi {
        let nama_simbol = simbol.get(alamat).map(|s| s.as_str());

        match terjemahkan_instruksi(inst, *alamat, nama_simbol) {
            Ok(ops) => {
                for op in ops {
                    match &op {
                        IrOp::Label { nama } => {
                            // Mulai blok baru saat label ditemukan
                            if !blok_saat_ini.ops.is_empty() {
                                fungsi.blok.push(std::mem::replace(
                                    &mut blok_saat_ini,
                                    IrBasicBlock {
                                        label: format!("blok_{blok_index}"),
                                        ops: Vec::new(),
                                    },
                                ));
                                blok_index += 1;
                            }
                            blok_saat_ini.label = nama.clone();
                        }
                        IrOp::Jmp { .. } | IrOp::JmpCond { .. } => {
                            blok_saat_ini.ops.push(op);
                            // Akhiri blok setelah lompat
                            fungsi.blok.push(std::mem::replace(
                                &mut blok_saat_ini,
                                IrBasicBlock {
                                    label: format!("blok_{blok_index}"),
                                    ops: Vec::new(),
                                },
                            ));
                            blok_index += 1;
                        }
                        IrOp::Ret => {
                            blok_saat_ini.ops.push(op);
                            // Akhiri blok setelah return
                            fungsi.blok.push(std::mem::replace(
                                &mut blok_saat_ini,
                                IrBasicBlock {
                                    label: format!("blok_{blok_index}"),
                                    ops: Vec::new(),
                                },
                            ));
                            blok_index += 1;
                        }
                        _ => {
                            blok_saat_ini.ops.push(op);
                        }
                    }
                }
            }
            Err(_) => {
                // Instruksi yang gagal diterjemahkan: tambahkan no-op
                blok_saat_ini.ops.push(IrOp::Nop);
            }
        }
    }

    // Tambahkan blok terakhir jika ada isi
    if !blok_saat_ini.ops.is_empty() {
        fungsi.blok.push(blok_saat_ini);
    }

    // Set entri ke blok pertama bila ada
    if fungsi.entri.is_none() && !fungsi.blok.is_empty() {
        fungsi.entri = Some(fungsi.blok[0].label.clone());
    }

    IrModule {
        fungsi: vec![fungsi],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terjemahkan_ret() {
        let inst = Arm64Instruction::dari_raw(0xD65F0000); // RET X0
        let ops = terjemahkan_instruksi(&inst, 0x1000, None).unwrap();
        assert_eq!(ops.len(), 1);
        assert!(matches!(ops[0], IrOp::Ret));
    }

    #[test]
    fn terjemahkan_svc() {
        let inst = Arm64Instruction::dari_raw(0xD4000000); // SVC #0
        let ops = terjemahkan_instruksi(&inst, 0x1000, None).unwrap();
        assert_eq!(ops.len(), 1);
        assert!(matches!(ops[0], IrOp::Syscall { .. }));
    }

    #[test]
    fn terjemahkan_branch() {
        let inst = Arm64Instruction::dari_raw(0x14000004); // B imm26
        let ops = terjemahkan_instruksi(&inst, 0x1000, None).unwrap();
        assert!(ops.iter().any(|op| matches!(op, IrOp::Label { .. })));
        assert!(ops.iter().any(|op| matches!(op, IrOp::Jmp { .. })));
    }

    #[test]
    fn terjemahkan_data_processing() {
        let inst = Arm64Instruction::dari_raw(0x8B010000); // ADD X0, X1, X2
        let ops = terjemahkan_instruksi(&inst, 0x1000, None).unwrap();
        assert!(ops.iter().any(|op| matches!(op, IrOp::Add { .. })));
    }

    #[test]
    fn terjemahkan_movz() {
        // MOVZ X0, #42 = 0x52800540
        let inst = Arm64Instruction::dari_raw(0x52800540);
        let ops = terjemahkan_instruksi(&inst, 0x1000, None).unwrap();
        assert_eq!(ops.len(), 1);
        assert!(matches!(
            ops[0],
            IrOp::Mov {
                tujuan,
                sumber: IrOperand::Imm(42)
            } if tujuan.0 == 0
        ));
    }

    #[test]
    fn terjemahkan_unknown() {
        let inst = Arm64Instruction::dari_raw(0xDEADBEEF);
        let ops = terjemahkan_instruksi(&inst, 0x1000, None).unwrap();
        assert!(ops.iter().any(|op| matches!(op, IrOp::Nop)));
    }

    #[test]
    fn terjemahkan_urutan_dengan_simbol() {
        let instruksi = vec![
            (0x1000, Arm64Instruction::dari_raw(0xD65F0000)), // RET
            (0x1004, Arm64Instruction::dari_raw(0xD4000000)), // SVC
        ];

        let mut simbol = std::collections::HashMap::new();
        simbol.insert(0x1000, "fungsi_awal".to_string());

        let modul = terjemahkan_urutan(&instruksi, &simbol);
        assert_eq!(modul.fungsi.len(), 1);
        assert!(!modul.fungsi[0].blok.is_empty());
    }

    #[test]
    fn terjemahkan_float_add() {
        // FADD D0, D1, D2 = 0x80C20020
        let inst = Arm64Instruction::dari_raw(0x80C20020);
        let ops = terjemahkan_instruksi(&inst, 0x1000, None).unwrap();
        assert_eq!(ops.len(), 1);
        assert!(matches!(
            ops[0],
            IrOp::FAdd {
                tujuan,
                kiri: IrOperand::Reg(kiri),
                kanan: IrOperand::Reg(kanan),
            } if tujuan.0 == 0 && kiri.0 == 1 && kanan.0 == 2
        ));
    }

    #[test]
    fn terjemahkan_float_sub() {
        // FSUB D0, D1, D2 = 0xA0C20020
        let inst = Arm64Instruction::dari_raw(0xA0C20020);
        let ops = terjemahkan_instruksi(&inst, 0x1000, None).unwrap();
        assert_eq!(ops.len(), 1);
        assert!(matches!(
            ops[0],
            IrOp::FSub {
                tujuan,
                kiri: IrOperand::Reg(kiri),
                kanan: IrOperand::Reg(kanan),
            } if tujuan.0 == 0 && kiri.0 == 1 && kanan.0 == 2
        ));
    }

    #[test]
    fn terjemahkan_float_mul() {
        // FMUL D0, D1, D2 = 0xC0C20020
        let inst = Arm64Instruction::dari_raw(0xC0C20020);
        let ops = terjemahkan_instruksi(&inst, 0x1000, None).unwrap();
        assert_eq!(ops.len(), 1);
        assert!(matches!(
            ops[0],
            IrOp::FMul {
                tujuan,
                kiri: IrOperand::Reg(kiri),
                kanan: IrOperand::Reg(kanan),
            } if tujuan.0 == 0 && kiri.0 == 1 && kanan.0 == 2
        ));
    }

    #[test]
    fn terjemahkan_float_div() {
        // FDIV D0, D1, D2 = 0xE0C20020
        let inst = Arm64Instruction::dari_raw(0xE0C20020);
        let ops = terjemahkan_instruksi(&inst, 0x1000, None).unwrap();
        assert_eq!(ops.len(), 1);
        assert!(matches!(
            ops[0],
            IrOp::FDiv {
                tujuan,
                kiri: IrOperand::Reg(kiri),
                kanan: IrOperand::Reg(kanan),
            } if tujuan.0 == 0 && kiri.0 == 1 && kanan.0 == 2
        ));
    }
}
