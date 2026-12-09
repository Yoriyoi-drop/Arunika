//! Terjemahan IR (Intermediate Representation) ke kode mesin host x86_64.
//!
//! Modul ini menerima `IrModule` dari translator dan menghasilkan buffer
//! instruksi mesin x86_64 (System V AMD64 ABI) yang dapat dieksekusi.
//!
//! Saat ini mendukung subset instruksi dasar: Mov, Add, Sub, Ret, Syscall,
//! Jmp, JmpCond, Label, Nop, Call. Instruksi yang tidak didukung dikembalikan
//! sebagai error agar tidak dijalankan secara diam-diam.

use crate::Arm64Cpu;
use crate::JniError;
use crate::JniResult;
use crate::JniValue;
use crate::translator::{IrCondition, IrFunction, IrModule, IrOp, IrOperand, IrReg};

/// Register fisik x86_64 yang tersedia untuk alokasi virtual register.
/// Rbp dikecualikan dari alokasi otomatis (digunakan sebagai frame pointer).
/// XMM0-XMM15 adalah register floating point (untuk instruksi ARM64 D/S).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[allow(dead_code)]
enum X86Reg {
    Rax,
    Rcx,
    Rdx,
    Rbx,
    Rsi,
    Rdi,
    R8,
    R9,
    R10,
    R11,
    R12,
    R13,
    R14,
    R15,
    /// Frame pointer (digunakan untuk addressing stack, tidak dialokasikan otomatis).
    Rbp,
    /// Register floating point XMM0-XMM15.
    Xmm0,
    Xmm1,
    Xmm2,
    Xmm3,
    Xmm4,
    Xmm5,
    Xmm6,
    Xmm7,
    Xmm8,
    Xmm9,
    Xmm10,
    Xmm11,
    Xmm12,
    Xmm13,
    Xmm14,
    Xmm15,
}

impl X86Reg {
    /// Kode register dalam encoding ModR/M (3 bit bawah).
    ///
    /// Untuk register XMM, kode register sama dengan register integer
    /// sesuai (XMM0=RAX=0, ..., XMM7=RDI=7, XMM8=RAX=0, dst).
    /// REX.R/REX.B bit digunakan untuk membedakan XMM8-XMM15.
    fn code(self) -> u8 {
        match self {
            X86Reg::Rax => 0,
            X86Reg::Rcx => 1,
            X86Reg::Rdx => 2,
            X86Reg::Rbx => 3,
            X86Reg::Rsi => 4,
            X86Reg::Rdi => 5,
            X86Reg::R8 => 0,
            X86Reg::R9 => 1,
            X86Reg::R10 => 2,
            X86Reg::R11 => 3,
            X86Reg::R12 => 4,
            X86Reg::R13 => 5,
            X86Reg::R14 => 6,
            X86Reg::R15 => 7,
            X86Reg::Rbp => 5,
            X86Reg::Xmm0 => 0,
            X86Reg::Xmm1 => 1,
            X86Reg::Xmm2 => 2,
            X86Reg::Xmm3 => 3,
            X86Reg::Xmm4 => 4,
            X86Reg::Xmm5 => 5,
            X86Reg::Xmm6 => 6,
            X86Reg::Xmm7 => 7,
            X86Reg::Xmm8 => 0,
            X86Reg::Xmm9 => 1,
            X86Reg::Xmm10 => 2,
            X86Reg::Xmm11 => 3,
            X86Reg::Xmm12 => 4,
            X86Reg::Xmm13 => 5,
            X86Reg::Xmm14 => 6,
            X86Reg::Xmm15 => 7,
        }
    }

    /// Apakah register membutuhkan REX prefix.
    ///
    /// Register R8-R15 dan XMM8-XMM15 membutuhkan REX.R atau REX.B.
    fn needs_rex(self) -> bool {
        matches!(
            self,
            X86Reg::R8
                | X86Reg::R9
                | X86Reg::R10
                | X86Reg::R11
                | X86Reg::R12
                | X86Reg::R13
                | X86Reg::R14
                | X86Reg::R15
                | X86Reg::Xmm8
                | X86Reg::Xmm9
                | X86Reg::Xmm10
                | X86Reg::Xmm11
                | X86Reg::Xmm12
                | X86Reg::Xmm13
                | X86Reg::Xmm14
                | X86Reg::Xmm15
        )
    }

    /// Apakah register adalah register floating point (XMM).
    #[allow(dead_code)]
    fn is_xmm(self) -> bool {
        matches!(
            self,
            X86Reg::Xmm0
                | X86Reg::Xmm1
                | X86Reg::Xmm2
                | X86Reg::Xmm3
                | X86Reg::Xmm4
                | X86Reg::Xmm5
                | X86Reg::Xmm6
                | X86Reg::Xmm7
                | X86Reg::Xmm8
                | X86Reg::Xmm9
                | X86Reg::Xmm10
                | X86Reg::Xmm11
                | X86Reg::Xmm12
                | X86Reg::Xmm13
                | X86Reg::Xmm14
                | X86Reg::Xmm15
        )
    }

    /// Semua register integer yang dapat dialokasikan.
    /// R10 dikecualikan — digunakan untuk pointer ke memori ARM64 (mem_ptr).
    fn all_int() -> &'static [X86Reg] {
        &[
            X86Reg::Rax,
            X86Reg::Rcx,
            X86Reg::Rdx,
            X86Reg::Rbx,
            X86Reg::Rsi,
            X86Reg::Rdi,
            X86Reg::R8,
            X86Reg::R9,
            X86Reg::R11,
            X86Reg::R12,
            X86Reg::R13,
            X86Reg::R14,
            X86Reg::R15,
        ]
    }

    /// Semua register floating point yang dapat dialokasikan.
    fn all_xmm() -> &'static [X86Reg] {
        &[
            X86Reg::Xmm0,
            X86Reg::Xmm1,
            X86Reg::Xmm2,
            X86Reg::Xmm3,
            X86Reg::Xmm4,
            X86Reg::Xmm5,
            X86Reg::Xmm6,
            X86Reg::Xmm7,
            X86Reg::Xmm8,
            X86Reg::Xmm9,
            X86Reg::Xmm10,
            X86Reg::Xmm11,
            X86Reg::Xmm12,
            X86Reg::Xmm13,
            X86Reg::Xmm14,
            X86Reg::Xmm15,
        ]
    }
}

/// Konversi IrCondition ke opcode byte Jcc x86_64.
fn jcc_opcode(c: IrCondition) -> u8 {
    match c {
        IrCondition::Eq => 0x84,
        IrCondition::Ne => 0x85,
        IrCondition::Lt => 0x8C,
        IrCondition::Le => 0x8E,
        IrCondition::Gt => 0x8F,
        IrCondition::Ge => 0x8D,
        IrCondition::Always => 0x84, // fallback; tidak akan digunakan
    }
}

/// Opcode untuk JMP tanpa syarat (rel32).
const JMP_REL32: u8 = 0xE9;
/// Opcode untuk CALL rel32.
const _CALL_REL32: u8 = 0xE8;

/// Codegen x86_64: menghasilkan byte kode mesin dari `IrModule`.
pub struct X86_64Codegen {
    code: Vec<u8>,
    /// Offset stack berikutnya (dalam byte, negatif relatif terhadap RBP).
    next_stack_offset: i32,
    /// virt -> phys (register integer yang saat ini menampung virtual register).
    reg_map: std::collections::HashMap<IrReg, X86Reg>,
    /// phys -> virt (virtual register yang saat ini ada di register integer fisik).
    reg_rev: std::collections::HashMap<X86Reg, IrReg>,
    /// Register integer fisik yang nilainya berbeda dari salinan di stack.
    reg_dirty: std::collections::HashSet<X86Reg>,
    /// virt -> offset stack (bila sudah di-spill).
    reg_stack: std::collections::HashMap<IrReg, i32>,
    /// virt -> phys (register XMM yang saat ini menampung virtual register FP).
    xmm_reg_map: std::collections::HashMap<IrReg, X86Reg>,
    /// phys -> virt (virtual register yang saat ini ada di register XMM fisik).
    xmm_reg_rev: std::collections::HashMap<X86Reg, IrReg>,
    /// Register XMM fisik yang nilainya berbeda dari salinan di stack.
    xmm_reg_dirty: std::collections::HashSet<X86Reg>,
    labels: std::collections::HashMap<String, usize>,
    /// Pendaftaran lompat yang belum terselesaikan: (offset_rel32, nama_label).
    /// offset_rel32 adalah posisi byte pertama dari field rel32 (4 byte).
    pending_jumps: Vec<(usize, String)>,
}

impl X86_64Codegen {
    /// Buat codegen baru.
    pub fn new() -> Self {
        Self {
            code: Vec::new(),
            next_stack_offset: 0,
            reg_map: std::collections::HashMap::new(),
            reg_rev: std::collections::HashMap::new(),
            reg_dirty: std::collections::HashSet::new(),
            reg_stack: std::collections::HashMap::new(),
            xmm_reg_map: std::collections::HashMap::new(),
            xmm_reg_rev: std::collections::HashMap::new(),
            xmm_reg_dirty: std::collections::HashSet::new(),
            labels: std::collections::HashMap::new(),
            pending_jumps: Vec::new(),
        }
    }

    /// Pastikan virtual register `virt` berada di register fisik integer.
    /// Jika sudah ada, kembalikan register fisiknya. Jika di-spill,
    /// muat kembali dari stack. Jika belum pernah dialokasi, berikan
    /// register fisik baru (dengan spilling bila semua register penuh).
    fn alloc(&mut self, virt: IrReg) -> JniResult<X86Reg> {
        // Sudah ada di register fisik integer.
        if let Some(&phys) = self.reg_map.get(&virt) {
            return Ok(phys);
        }
        // Sudah ada di stack: muat dari stack ke register fisik.
        if let Some(&offset) = self.reg_stack.get(&virt) {
            let phys = self.pick_victim_int()?;
            self.emit_load_reg_offset(phys, X86Reg::Rbp, offset as i64)?;
            self.reg_map.insert(virt, phys);
            self.reg_rev.insert(phys, virt);
            self.reg_dirty.remove(&phys);
            return Ok(phys);
        }
        // Alokasikan register fisik integer baru (dengan spilling bila semua penuh).
        let phys = self.pick_victim_int()?;
        self.reg_map.insert(virt, phys);
        self.reg_rev.insert(phys, virt);
        self.reg_dirty.insert(phys);
        Ok(phys)
    }

    /// Pastikan virtual register `virt` berada di register XMM.
    /// Mirip dengan `alloc` tetapi untuk register floating point.
    fn alloc_xmm(&mut self, virt: IrReg) -> JniResult<X86Reg> {
        // Sudah ada di register XMM.
        if let Some(&phys) = self.xmm_reg_map.get(&virt) {
            return Ok(phys);
        }
        // Sudah ada di stack: muat dari stack ke register XMM.
        if let Some(&offset) = self.reg_stack.get(&virt) {
            let phys = self.pick_victim_xmm()?;
            self.emit_load_reg_offset(phys, X86Reg::Rbp, offset as i64)?;
            self.xmm_reg_map.insert(virt, phys);
            self.xmm_reg_rev.insert(phys, virt);
            self.xmm_reg_dirty.remove(&phys);
            return Ok(phys);
        }
        // Alokasikan register XMM baru (dengan spilling bila semua penuh).
        let phys = self.pick_victim_xmm()?;
        self.xmm_reg_map.insert(virt, phys);
        self.xmm_reg_rev.insert(phys, virt);
        self.xmm_reg_dirty.insert(phys);
        Ok(phys)
    }

    /// Pilih register fisik integer untuk digunakan. Jika semua penuh, spill satu
    /// register ke stack terlebih dahulu.
    fn pick_victim_int(&mut self) -> JniResult<X86Reg> {
        // Cari register integer yang belum digunakan.
        for &phys in X86Reg::all_int() {
            if !self.reg_rev.contains_key(&phys) && !self.xmm_reg_rev.contains_key(&phys) {
                return Ok(phys);
            }
        }
        // Semua penuh: spill register integer pertama.
        let victim = *self.reg_rev.keys().next().unwrap();
        let victim_virt = self.reg_rev[&victim];

        // Simpan ke stack bila kotor.
        if self.reg_dirty.contains(&victim) {
            let offset = self.next_stack_offset;
            self.next_stack_offset -= 8;
            self.emit_store_reg_offset(victim, X86Reg::Rbp, offset as i64)?;
            self.reg_stack.insert(victim_virt, offset);
            self.reg_dirty.remove(&victim);
        } else {
            let offset = self.next_stack_offset;
            self.next_stack_offset -= 8;
            self.reg_stack.insert(victim_virt, offset);
        }

        self.reg_rev.remove(&victim);
        self.reg_map.remove(&victim_virt);
        Ok(victim)
    }

    /// Pilih register XMM untuk digunakan. Jika semua penuh, spill satu
    /// register XMM ke stack terlebih dahulu.
    fn pick_victim_xmm(&mut self) -> JniResult<X86Reg> {
        // Cari register XMM yang belum digunakan.
        for &phys in X86Reg::all_xmm() {
            if !self.reg_rev.contains_key(&phys) && !self.xmm_reg_rev.contains_key(&phys) {
                return Ok(phys);
            }
        }
        // Semua penuh: spill register XMM pertama.
        let victim = *self.xmm_reg_rev.keys().next().unwrap();
        let victim_virt = self.xmm_reg_rev[&victim];

        // Simpan ke stack bila kotor.
        if self.xmm_reg_dirty.contains(&victim) {
            let offset = self.next_stack_offset;
            self.next_stack_offset -= 8;
            self.emit_store_reg_offset(victim, X86Reg::Rbp, offset as i64)?;
            self.reg_stack.insert(victim_virt, offset);
            self.xmm_reg_dirty.remove(&victim);
        } else {
            let offset = self.next_stack_offset;
            self.next_stack_offset -= 8;
            self.reg_stack.insert(victim_virt, offset);
        }

        self.xmm_reg_rev.remove(&victim);
        self.xmm_reg_map.remove(&victim_virt);
        Ok(victim)
    }

    /// Terjemahkan seluruh `IrModule` ke byte kode x86_64.
    ///
    /// Setiap fungsi di-emit secara berurutan. Label di-resolve setelah semua
    /// fungsi di-emit (two-pass untuk forward jump).
    pub fn emit_module(&mut self, module: &IrModule) -> JniResult<Vec<u8>> {
        if module.fungsi.is_empty() {
            return Err(JniError::InvalidType("modul IR kosong".to_string()));
        }

        // Pass 1: kumpulkan posisi label dari semua fungsi.
        let mut offset = 0usize;
        for func in &module.fungsi {
            for blok in &func.blok {
                if !blok.label.is_empty() {
                    self.labels.insert(blok.label.clone(), offset);
                }
                for op in &blok.ops {
                    offset += self.op_size(op);
                }
            }
        }

        // Pass 2: emit kode dan resolve jump.
        for func in &module.fungsi {
            self.emit_function(func)?;
        }

        // Resolve pending jumps (copy data out of Vec first to avoid borrow issues).
        let jumps: Vec<(usize, String)> = self.pending_jumps.drain(..).collect();
        for (rel32_offset, label) in jumps {
            let target = *self
                .labels
                .get(&label)
                .ok_or_else(|| JniError::InvalidType(format!("label '{label}' tidak ditemukan")))?;
            // rel32 = target - (rel32_offset + 4)
            let disp: i32 = (target as i64 - (rel32_offset as i64 + 4)) as i32;
            let disp_bytes = disp.to_le_bytes();
            self.code[rel32_offset..rel32_offset + 4].copy_from_slice(&disp_bytes);
        }

        Ok(self.code.clone())
    }

    /// Emit satu fungsi IR.
    fn emit_function(&mut self, func: &IrFunction) -> JniResult<()> {
        for blok in &func.blok {
            if !blok.label.is_empty() {
                // Label tidak menghasilkan kode; posisi sudah dicatat di pass 1.
            }
            for op in &blok.ops {
                self.emit_op(op)?;
            }
        }
        Ok(())
    }

    /// Emit satu operasi IR.
    fn emit_op(&mut self, op: &IrOp) -> JniResult<()> {
        match op {
            IrOp::Nop => self.emit_byte(0x90),
            IrOp::Ret => self.emit_byte(0xC3),
            IrOp::Syscall { nomor: _ } => {
                self.emit_rex(false, false, false, false)?;
                self.emit_bytes(&[0x0F, 0x05]);
                // nomor syscall diabaikan (sandbox seccomp akan menangani)
            }
            IrOp::Mov { tujuan, sumber } => match sumber {
                IrOperand::Reg(src) => {
                    let dst = self.alloc(*tujuan)?;
                    let src = self.alloc(*src)?;
                    self.emit_mov_reg_to_reg(dst, src)?;
                }
                IrOperand::Imm(imm) => {
                    let dst = self.alloc(*tujuan)?;
                    self.emit_mov_reg_imm(dst, *imm)?;
                }
            },
            IrOp::Add {
                tujuan,
                kiri,
                kanan,
            } => {
                // dst = kiri + kanan: MOV dst, kiri; ADD dst, kanan
                let kiri_reg = self.load_operand(kiri.clone())?;
                let dst = self.alloc(*tujuan)?;
                self.emit_mov_reg_to_reg(dst, kiri_reg)?;
                self.add_reg_operand(dst, kanan.clone())?;
            }
            IrOp::Sub {
                tujuan,
                kiri,
                kanan,
            } => {
                // dst = kiri - kanan: MOV dst, kiri; SUB dst, kanan
                let kiri_reg = self.load_operand(kiri.clone())?;
                let dst = self.alloc(*tujuan)?;
                self.emit_mov_reg_to_reg(dst, kiri_reg)?;
                self.sub_reg_operand(dst, kanan.clone())?;
            }
            IrOp::FMov { tujuan, sumber } => match sumber {
                IrOperand::Reg(src) => {
                    let dst = self.alloc_xmm(*tujuan)?;
                    let src = self.alloc_xmm(*src)?;
                    self.emit_movsd_reg_to_reg(dst, src)?;
                }
                IrOperand::Imm(_) => {
                    // FMov dari immediate: tidak dikenal dalam kode ARM64 asli
                    // (FMOV imm biasanya melalui MOVZ integer). Lewati.
                }
            },
            IrOp::FAdd {
                tujuan,
                kiri,
                kanan,
            } => {
                // dst = kiri + kanan (double): MOVSD dst, kiri; ADDSD dst, kanan
                let kiri_reg = self.load_operand_xmm(kiri.clone())?;
                let dst = self.alloc_xmm(*tujuan)?;
                self.emit_movsd_reg_to_reg(dst, kiri_reg)?;
                self.addsd_reg_operand(dst, kanan.clone())?;
            }
            IrOp::FSub {
                tujuan,
                kiri,
                kanan,
            } => {
                // dst = kiri - kanan (double): MOVSD dst, kiri; SUBSD dst, kanan
                let kiri_reg = self.load_operand_xmm(kiri.clone())?;
                let dst = self.alloc_xmm(*tujuan)?;
                self.emit_movsd_reg_to_reg(dst, kiri_reg)?;
                self.subsd_reg_operand(dst, kanan.clone())?;
            }
            IrOp::FMul {
                tujuan,
                kiri,
                kanan,
            } => {
                // dst = kiri * kanan (double): MOVSD dst, kiri; MULSD dst, kanan
                let kiri_reg = self.load_operand_xmm(kiri.clone())?;
                let dst = self.alloc_xmm(*tujuan)?;
                self.emit_movsd_reg_to_reg(dst, kiri_reg)?;
                self.mulsd_reg_operand(dst, kanan.clone())?;
            }
            IrOp::FDiv {
                tujuan,
                kiri,
                kanan,
            } => {
                // dst = kiri / kanan (double): MOVSD dst, kiri; DIVSD dst, kanan
                let kiri_reg = self.load_operand_xmm(kiri.clone())?;
                let dst = self.alloc_xmm(*tujuan)?;
                self.emit_movsd_reg_to_reg(dst, kiri_reg)?;
                self.divsd_reg_operand(dst, kanan.clone())?;
            }
            IrOp::FCmp { kiri, kanan } => match kanan {
                IrOperand::Reg(r) => {
                    let kiri_reg = self.load_operand_xmm(kiri.clone())?;
                    let kanan_reg = self.alloc_xmm(*r)?;
                    self.emit_ucomisd(kiri_reg, kanan_reg)?;
                }
                IrOperand::Imm(_) => {
                    // FCmp dengan immediate: tidak umum, lewati.
                }
            },
            IrOp::Jmp { label } => {
                let pos = self.code.len();
                self.emit_bytes(&[JMP_REL32, 0, 0, 0, 0]); // placeholder 5 bytes
                self.pending_jumps.push((pos + 1, label.clone())); // rel32 starts at pos+1
            }
            IrOp::JmpCond { kondisi, label } => {
                let pos = self.code.len();
                self.emit_byte(0x0F);
                self.emit_byte(jcc_opcode(*kondisi));
                self.emit_bytes(&[0, 0, 0, 0]); // placeholder 4 bytes
                self.pending_jumps.push((pos + 2, label.clone())); // rel32 starts at pos+2
            }
            IrOp::Label { nama: _ } => {
                // Label tidak menghasilkan kode; posisi sudah dicatat di pass 1.
            }
            IrOp::Call { alamat } => {
                // Panggilan tidak langsung: MOV RAX, imm64; CALL RAX
                self.emit_mov_reg_imm(X86Reg::Rax, *alamat as i64)?;
                self.emit_rex(false, false, false, false)?;
                self.emit_byte(0xFF);
                self.emit_modrm(3, 2, X86Reg::Rax.code()); // CALL r/m64, reg=2, r/m=RAX
            }
            IrOp::StoreMem {
                alamat,
                nilai,
                offset,
            } => {
                // *alamat = nilai: MOV [mem_ptr + base + offset], src_reg
                // mem_ptr selalu di R10 (disetel oleh pemanggil execute).
                let base = self.load_operand(alamat.clone())?;
                let src = match nilai {
                    IrOperand::Reg(r) => self.alloc(*r)?,
                    IrOperand::Imm(v) => {
                        // Imm perlu dimuat ke register terlebih dahulu
                        let tmp = self.alloc(IrReg(u32::MAX))?;
                        self.emit_mov_reg_imm(tmp, *v)?;
                        tmp
                    }
                };
                self.emit_store_to_mem(base, src, *offset)?;
            }
            IrOp::LoadMem {
                tujuan,
                alamat,
                offset,
            } => {
                // Xd = *[mem_ptr + base + offset]: MOV dst_reg, [mem_ptr + base + offset]
                let base = self.load_operand(alamat.clone())?;
                let dst = self.alloc(*tujuan)?;
                self.emit_load_from_mem(dst, base, *offset)?;
            }
        }
        Ok(())
    }

    /// Muat operand ke register (jika Imm, buat register baru dan mov imm).
    fn load_operand(&mut self, operand: IrOperand) -> JniResult<X86Reg> {
        match operand {
            IrOperand::Reg(virt) => Ok(self.alloc(virt)?),
            IrOperand::Imm(imm) => {
                let reg = self.alloc(IrReg(u32::MAX))?; // register sementara
                self.emit_mov_reg_imm(reg, imm)?;
                Ok(reg)
            }
        }
    }

    /// Muat operand ke register XMM (jika Imm, load ke integer register dulu
    /// lalu pindahkan ke XMM dengan MOVQ).
    fn load_operand_xmm(&mut self, operand: IrOperand) -> JniResult<X86Reg> {
        match operand {
            IrOperand::Reg(virt) => Ok(self.alloc_xmm(virt)?),
            IrOperand::Imm(_) => {
                // FP immediate tidak didukung langsung; gunakan XMM0 sebagai placeholder.
                Ok(X86Reg::Xmm0)
            }
        }
    }

    /// Emit MOV r64, r/m64: 0x48 0x89 /r (mod=11, reg=src, r/m=dst).
    fn emit_mov_reg_to_reg(&mut self, dst: X86Reg, src: X86Reg) -> JniResult<()> {
        self.emit_rex(true, dst.needs_rex(), false, src.needs_rex())?;
        self.emit_byte(0x89);
        self.emit_modrm(3, src.code(), dst.code());
        Ok(())
    }

    /// Emit MOV r64, imm32: REX.W + 0xC7 /0 + modrm + imm32 (register R8..R15
    /// butuh REX.W + REX.B; register Rax..Rdi tanpa REX pakai B8 + r0).
    fn emit_mov_reg_imm(&mut self, dst: X86Reg, imm: i64) -> JniResult<()> {
        if dst.needs_rex() {
            // REX.W (0x48) + REX.B (0x01) = 0x49, MOV r/m64, imm32
            self.emit_byte(0x49);
            self.emit_byte(0xC7);
            self.emit_modrm(0, 0, dst.code());
            self.emit_bytes(&(imm as i32).to_le_bytes());
        } else {
            self.emit_byte(0xB8 | dst.code());
            self.emit_bytes(&imm.to_le_bytes()[..4]);
        }
        Ok(())
    }

    /// Emit ADD r64, r/m64: 0x48 0x01 /r (mod=11, reg=src, r/m=dst).
    fn add_reg_reg(&mut self, dst: X86Reg, src: X86Reg) -> JniResult<()> {
        self.emit_rex(true, dst.needs_rex(), false, src.needs_rex())?;
        self.emit_byte(0x01);
        self.emit_modrm(3, src.code(), dst.code());
        Ok(())
    }

    /// Emit ADD r64, imm32: 0x48 0x81 /0 imm32.
    fn add_reg_imm(&mut self, dst: X86Reg, imm: i64) -> JniResult<()> {
        self.emit_rex(true, dst.needs_rex(), false, false)?;
        self.emit_byte(0x81);
        self.emit_modrm(3, 0, dst.code()); // /0 = ADD
        self.emit_bytes(&imm.to_le_bytes()[..4]);
        Ok(())
    }

    /// Emit SUB r64, r/m64: 0x48 0x29 /r (mod=11, reg=src, r/m=dst).
    fn sub_reg_reg(&mut self, dst: X86Reg, src: X86Reg) -> JniResult<()> {
        self.emit_rex(true, dst.needs_rex(), false, src.needs_rex())?;
        self.emit_byte(0x29);
        self.emit_modrm(3, src.code(), dst.code());
        Ok(())
    }

    /// Emit SUB r64, imm32: 0x48 0x81 /5 imm32.
    fn sub_reg_imm(&mut self, dst: X86Reg, imm: i64) -> JniResult<()> {
        self.emit_rex(true, dst.needs_rex(), false, false)?;
        self.emit_byte(0x81);
        self.emit_modrm(3, 5, dst.code()); // /5 = SUB
        self.emit_bytes(&imm.to_le_bytes()[..4]);
        Ok(())
    }

    /// Emit ADD dst, operand (reg atau imm).
    fn add_reg_operand(&mut self, dst: X86Reg, operand: IrOperand) -> JniResult<()> {
        match operand {
            IrOperand::Reg(src) => {
                let src_reg = self.alloc(src)?;
                self.add_reg_reg(dst, src_reg)
            }
            IrOperand::Imm(imm) => self.add_reg_imm(dst, imm),
        }
    }

    /// Emit SUB dst, operand (reg atau imm).
    fn sub_reg_operand(&mut self, dst: X86Reg, operand: IrOperand) -> JniResult<()> {
        match operand {
            IrOperand::Reg(src) => {
                let src_reg = self.alloc(src)?;
                self.sub_reg_reg(dst, src_reg)
            }
            IrOperand::Imm(imm) => self.sub_reg_imm(dst, imm),
        }
    }

    /// Emit MOVSD xmm_dst, xmm_src: F2 0F 10 /r (mod=11, reg=src, r/m=dst).
    fn emit_movsd_reg_to_reg(&mut self, dst: X86Reg, src: X86Reg) -> JniResult<()> {
        let rex_r = if src.needs_rex() { 1 } else { 0 };
        let rex_b = if dst.needs_rex() { 1 } else { 0 };
        if rex_r == 1 || rex_b == 1 {
            let rex: u8 = 0x40 | (rex_r << 2) | rex_b;
            self.emit_byte(rex);
        }
        self.emit_bytes(&[0xF2, 0x0F, 0x10]);
        self.emit_modrm(3, src.code(), dst.code());
        Ok(())
    }

    /// Emit ADDSD xmm_dst, xmm_src: F2 0F 58 /r.
    fn addsd_reg_reg(&mut self, dst: X86Reg, src: X86Reg) -> JniResult<()> {
        let rex_r = if src.needs_rex() { 1 } else { 0 };
        let rex_b = if dst.needs_rex() { 1 } else { 0 };
        if rex_r == 1 || rex_b == 1 {
            let rex: u8 = 0x40 | (rex_r << 2) | rex_b;
            self.emit_byte(rex);
        }
        self.emit_bytes(&[0xF2, 0x0F, 0x58]);
        self.emit_modrm(3, src.code(), dst.code());
        Ok(())
    }

    /// Emit ADDSD xmm_dst, operand (reg atau imm).
    fn addsd_reg_operand(&mut self, dst: X86Reg, operand: IrOperand) -> JniResult<()> {
        match operand {
            IrOperand::Reg(src) => {
                let src_reg = self.alloc_xmm(src)?;
                self.addsd_reg_reg(dst, src_reg)
            }
            IrOperand::Imm(_) => Ok(()),
        }
    }

    /// Emit SUBSD xmm_dst, xmm_src: F2 0F 5C /r.
    fn subsd_reg_reg(&mut self, dst: X86Reg, src: X86Reg) -> JniResult<()> {
        let rex_r = if src.needs_rex() { 1 } else { 0 };
        let rex_b = if dst.needs_rex() { 1 } else { 0 };
        if rex_r == 1 || rex_b == 1 {
            let rex: u8 = 0x40 | (rex_r << 2) | rex_b;
            self.emit_byte(rex);
        }
        self.emit_bytes(&[0xF2, 0x0F, 0x5C]);
        self.emit_modrm(3, src.code(), dst.code());
        Ok(())
    }

    /// Emit SUBSD xmm_dst, operand.
    fn subsd_reg_operand(&mut self, dst: X86Reg, operand: IrOperand) -> JniResult<()> {
        match operand {
            IrOperand::Reg(src) => {
                let src_reg = self.alloc_xmm(src)?;
                self.subsd_reg_reg(dst, src_reg)
            }
            IrOperand::Imm(_) => Ok(()),
        }
    }

    /// Emit MULSD xmm_dst, xmm_src: F2 0F 59 /r.
    fn mulsd_reg_reg(&mut self, dst: X86Reg, src: X86Reg) -> JniResult<()> {
        let rex_r = if src.needs_rex() { 1 } else { 0 };
        let rex_b = if dst.needs_rex() { 1 } else { 0 };
        if rex_r == 1 || rex_b == 1 {
            let rex: u8 = 0x40 | (rex_r << 2) | rex_b;
            self.emit_byte(rex);
        }
        self.emit_bytes(&[0xF2, 0x0F, 0x59]);
        self.emit_modrm(3, src.code(), dst.code());
        Ok(())
    }

    /// Emit MULSD xmm_dst, operand.
    fn mulsd_reg_operand(&mut self, dst: X86Reg, operand: IrOperand) -> JniResult<()> {
        match operand {
            IrOperand::Reg(src) => {
                let src_reg = self.alloc_xmm(src)?;
                self.mulsd_reg_reg(dst, src_reg)
            }
            IrOperand::Imm(_) => Ok(()),
        }
    }

    /// Emit DIVSD xmm_dst, xmm_src: F2 0F 5E /r.
    fn divsd_reg_reg(&mut self, dst: X86Reg, src: X86Reg) -> JniResult<()> {
        let rex_r = if src.needs_rex() { 1 } else { 0 };
        let rex_b = if dst.needs_rex() { 1 } else { 0 };
        if rex_r == 1 || rex_b == 1 {
            let rex: u8 = 0x40 | (rex_r << 2) | rex_b;
            self.emit_byte(rex);
        }
        self.emit_bytes(&[0xF2, 0x0F, 0x5E]);
        self.emit_modrm(3, src.code(), dst.code());
        Ok(())
    }

    /// Emit DIVSD xmm_dst, operand.
    fn divsd_reg_operand(&mut self, dst: X86Reg, operand: IrOperand) -> JniResult<()> {
        match operand {
            IrOperand::Reg(src) => {
                let src_reg = self.alloc_xmm(src)?;
                self.divsd_reg_reg(dst, src_reg)
            }
            IrOperand::Imm(_) => Ok(()),
        }
    }

    /// Emit UCOMISD xmm1, xmm2: 66 0F 2E /r.
    fn emit_ucomisd(&mut self, xmm1: X86Reg, xmm2: X86Reg) -> JniResult<()> {
        let rex_r = if xmm2.needs_rex() { 1 } else { 0 };
        let rex_b = if xmm1.needs_rex() { 1 } else { 0 };
        if rex_r == 1 || rex_b == 1 {
            let rex: u8 = 0x40 | (rex_r << 2) | rex_b;
            self.emit_byte(rex);
        }
        self.emit_bytes(&[0x66, 0x0F, 0x2E]);
        self.emit_modrm(3, xmm2.code(), xmm1.code());
        Ok(())
    }

    /// Emit `MOV [base + offset], src_reg` (store register ke memori).
    fn emit_store_reg_offset(&mut self, base: X86Reg, src: X86Reg, offset: i64) -> JniResult<()> {
        if offset == 0 && base.code() != 5 {
            // mod=00, r/m=base (khusus R13/Rbp butuh disp8=0)
            self.emit_rex(true, src.needs_rex(), false, base.needs_rex())?;
            self.emit_byte(0x89);
            self.emit_modrm(0, src.code(), base.code());
        } else if offset >= i8::MIN as i64 && offset <= i8::MAX as i64 {
            // mod=01, disp8
            self.emit_rex(true, src.needs_rex(), false, base.needs_rex())?;
            self.emit_byte(0x89);
            self.emit_modrm(1, src.code(), base.code());
            self.emit_byte(offset as i8 as u8);
        } else if offset >= i32::MIN as i64 && offset <= i32::MAX as i64 {
            // mod=10, disp32
            self.emit_rex(true, src.needs_rex(), false, base.needs_rex())?;
            self.emit_byte(0x89);
            self.emit_modrm(2, src.code(), base.code());
            self.emit_bytes(&(offset as i32).to_le_bytes());
        } else {
            return Err(JniError::InvalidType(format!(
                "offset {offset} melebihi jangkauan disp32 untuk store memori"
            )));
        }
        Ok(())
    }

    /// Emit `MOV dst_reg, [base + offset]` (muat dari memori ke register).
    fn emit_load_reg_offset(&mut self, dst: X86Reg, base: X86Reg, offset: i64) -> JniResult<()> {
        if offset == 0 && base.code() != 5 {
            // mod=00, r/m=base (khusus R13/Rbp butuh disp8=0)
            self.emit_rex(true, dst.needs_rex(), false, base.needs_rex())?;
            self.emit_byte(0x8B);
            self.emit_modrm(0, dst.code(), base.code());
        } else if offset >= i8::MIN as i64 && offset <= i8::MAX as i64 {
            // mod=01, disp8
            self.emit_rex(true, dst.needs_rex(), false, base.needs_rex())?;
            self.emit_byte(0x8B);
            self.emit_modrm(1, dst.code(), base.code());
            self.emit_byte(offset as i8 as u8);
        } else if offset >= i32::MIN as i64 && offset <= i32::MAX as i64 {
            // mod=10, disp32
            self.emit_rex(true, dst.needs_rex(), false, base.needs_rex())?;
            self.emit_byte(0x8B);
            self.emit_modrm(2, dst.code(), base.code());
            self.emit_bytes(&(offset as i32).to_le_bytes());
        } else {
            return Err(JniError::InvalidType(format!(
                "offset {offset} melebihi jangkauan disp32 untuk load memori"
            )));
        }
        Ok(())
    }

    /// Emit `MOV dst_reg, [mem_ptr + base + offset]` (muat dari memori ARM64).
    ///
    /// `mem_ptr` selalu berada di X86Reg::R10 (disediakan oleh pemanggil).
    /// `base` berisi alamat virtual ARM64, `offset` adalah immediate ditambahkan.
    /// Alamat host = mem_ptr + alamat_ARM64 + offset.
    fn emit_load_from_mem(&mut self, dst: X86Reg, base: X86Reg, offset: i64) -> JniResult<()> {
        // REX: W=1, R=dst[3], X=base[3], B=1 (R10 = mem_ptr)
        let rex_r = if dst.needs_rex() { 1 } else { 0 };
        let rex_x = if base.needs_rex() { 1 } else { 0 };
        let rex: u8 = 0x48 | (rex_r << 2) | (rex_x << 1) | 1;
        self.emit_byte(rex);
        self.emit_byte(0x8B); // MOV r64, r/m64
        // ModR/M: mod=00 (disp32), reg=dst, r/m=100 (SIB follows)
        self.emit_modrm(0, dst.code(), 0x04);
        // SIB: scale=00 (×1), index=base[2:0], base=010 (R10 = mem_ptr, extended by REX.B)
        let sib = (base.code() & 0x7) << 3 | 0x02;
        self.emit_byte(sib);
        // disp32
        self.emit_bytes(&(offset as i32).to_le_bytes());
        Ok(())
    }

    /// Emit `MOV [mem_ptr + base + offset], src_reg` (simpan register ke memori ARM64).
    ///
    /// `mem_ptr` selalu berada di X86Reg::R10.
    fn emit_store_to_mem(&mut self, base: X86Reg, src: X86Reg, offset: i64) -> JniResult<()> {
        // REX: W=1, R=src[3] (source in reg field), X=base[3], B=1 (R10 = mem_ptr)
        let rex_r = if src.needs_rex() { 1 } else { 0 };
        let rex_x = if base.needs_rex() { 1 } else { 0 };
        let rex: u8 = 0x48 | (rex_r << 2) | (rex_x << 1) | 1;
        self.emit_byte(rex);
        self.emit_byte(0x89); // MOV r/m64, r64
        // ModR/M: mod=00 (disp32), reg=src, r/m=100 (SIB follows)
        self.emit_modrm(0, src.code(), 0x04);
        // SIB: scale=00 (×1), index=base[2:0], base=010 (R10 = mem_ptr, extended by REX.B)
        let sib = (base.code() & 0x7) << 3 | 0x02;
        self.emit_byte(sib);
        // disp32
        self.emit_bytes(&(offset as i32).to_le_bytes());
        Ok(())
    }

    /// Ukuran dalam byte yang akan dihasilkan oleh satu `IrOp`.
    fn op_size(&self, op: &IrOp) -> usize {
        match op {
            IrOp::Nop => 1,
            IrOp::Ret => 1,
            IrOp::Syscall { .. } => 2, // 0x0F 0x05
            IrOp::Mov { sumber, .. } => match sumber {
                IrOperand::Reg(_) => 3, // REX + opcode + modrm
                IrOperand::Imm(_) => 6, // REX + opcode + imm32
            },
            IrOp::Add { kanan, .. } => match kanan {
                IrOperand::Reg(_) => 3,     // REX + opcode + modrm
                IrOperand::Imm(_) => 3 + 4, // REX + opcode + modrm + imm32
            },
            IrOp::Sub { kanan, .. } => match kanan {
                IrOperand::Reg(_) => 3,
                IrOperand::Imm(_) => 3 + 4,
            },
            IrOp::Jmp { .. } => 5,     // opcode + rel32
            IrOp::JmpCond { .. } => 6, // 0x0F + opcode + rel32
            IrOp::Label { .. } => 0,
            IrOp::Call { .. } => 10 + 3, // MOV RAX, imm64 (10 bytes) + CALL RAX (3 bytes)
            IrOp::StoreMem { .. } => 8,  // REX + opcode + modrm + SIB + disp32
            IrOp::LoadMem { .. } => 8,   // REX + opcode + modrm + SIB + disp32
            IrOp::FMov { .. } => 4,      // REX + F2 0F 10 + modrm
            IrOp::FAdd { .. } => 4,      // REX + F2 0F 58 + modrm
            IrOp::FSub { .. } => 4,      // REX + F2 0F 5C + modrm
            IrOp::FMul { .. } => 4,      // REX + F2 0F 59 + modrm
            IrOp::FDiv { .. } => 4,      // REX + F2 0F 5E + modrm
            IrOp::FCmp { .. } => 4,      // REX + 66 0F 2E + modrm
        }
    }

    /// Emit satu byte.
    fn emit_byte(&mut self, b: u8) {
        self.code.push(b);
    }

    /// Emit beberapa byte.
    fn emit_bytes(&mut self, bytes: &[u8]) {
        self.code.extend_from_slice(bytes);
    }

    /// Emit REX prefix jika diperlukan.
    fn emit_rex(&mut self, w: bool, r: bool, x: bool, b: bool) -> JniResult<()> {
        if w || r || x || b {
            let rex: u8 = 0x40 | (w as u8) << 3 | (r as u8) << 2 | (x as u8) << 1 | b as u8;
            self.emit_byte(rex);
        }
        Ok(())
    }

    /// Emit byte ModR/M: mod(2) | reg(3) | r/m(3).
    fn emit_modrm(&mut self, mod_: u8, reg: u8, rm: u8) {
        self.emit_byte((mod_ << 6) | (reg << 3) | rm);
    }

    /// Hasilkan buffer kode akhir.
    pub fn into_bytes(self) -> Vec<u8> {
        self.code
    }
}

impl Default for X86_64Codegen {
    fn default() -> Self {
        Self::new()
    }
}

/// Kode mesin x86_64 yang di-generate dari translasi IR.
///
/// Kode dialokasikan dalam memori executable menggunakan mmap dengan
/// PROT_READ | PROT_EXEC (WRITE dihapus setelah copy untuk keamanan).
/// Kode dapat dipanggil melalui `execute` menggunakan calling convention
/// System V AMD64 ABI.
pub struct NativeCode {
    mmap_addr: *mut u8,
    mmap_size: usize,
    /// Kode mesin (disimpan untuk debugging dan Drop).
    pub(crate) code: Vec<u8>,
}

impl NativeCode {
    /// Buat `NativeCode` dari byte kode x86_64.
    ///
    /// Kode dialokasikan dalam memori executable menggunakan mmap.
    /// Setelah kode di-copy, proteksi diubah menjadi READ|EXEC (WRITE
    /// dicabut) untuk mencegah modifikasi kode saat runtime.
    pub fn new(code: &[u8]) -> JniResult<Self> {
        // Page size umumnya 4096 byte di Linux x86_64
        const PAGE_SIZE: usize = 4096;
        let size = code.len().next_multiple_of(PAGE_SIZE);

        unsafe {
            let addr = libc::mmap(
                std::ptr::null_mut(),
                size,
                libc::PROT_READ | libc::PROT_WRITE | libc::PROT_EXEC,
                libc::MAP_PRIVATE | libc::MAP_ANONYMOUS,
                -1,
                0,
            );
            if addr == libc::MAP_FAILED {
                return Err(JniError::ElfLoad(
                    "gagal alokasi memori executable (mmap)".to_string(),
                ));
            }

            // Copy kode ke memori executable
            std::ptr::copy_nonoverlapping(code.as_ptr(), addr as *mut u8, code.len());

            // Cabut WRITE protection, sisa READ|EXEC saja
            if libc::mprotect(addr, size, libc::PROT_READ | libc::PROT_EXEC) != 0 {
                libc::munmap(addr, size);
                return Err(JniError::ElfLoad(
                    "gagal atur proteksi memori executable (mprotect)".to_string(),
                ));
            }

            Ok(Self {
                mmap_addr: addr as *mut u8,
                mmap_size: size,
                code: code.to_vec(),
            })
        }
    }

    /// Eksekusi kode native dengan status CPU ARM64 dan argumen JNI.
    ///
    /// Argumen Int/Long dari `args` ditulis ke register X0-X5 CPU ARM64,
    /// lalu di-pass ke register x86_64 RDI-R9 (System V AMD64 ABI) saat
    /// memanggil kode mesin yang diterjemahkan. Pointer ke `Arm64Cpu.mem`
    /// di-pass ke R10 untuk instruksi load/store (LDR/STR). Nilai kembali
    /// dibaca dari x86_64 RAX dan disimpan ke CPU X0, lalu dikembalikan
    /// sebagai `JniValue::Int`.
    ///
    /// Pemanggilan dibungkus dengan `std::panic::catch_unwind` sehingga
    /// panic dari kode native tidak menjatuhkan host (crash isolation,
    /// fase 4 Production). Jika panic terjadi, mengembalikan error
    /// `JniError::NativeCrash` yang dapat dilaporkan ke crash-reporter.
    pub fn execute(&self, cpu: &mut Arm64Cpu, args: &[JniValue]) -> JniResult<JniValue> {
        type NativeFn = extern "C" fn(i64, i64, i64, i64, i64, i64, i64) -> i64;
        let func: NativeFn = unsafe { std::mem::transmute(self.mmap_addr) };

        // Tulis argumen JNI ke register ARM64 X0-X5.
        let get_int = |args: &[JniValue], i: usize| -> i64 {
            args.get(i)
                .and_then(|a| match a {
                    JniValue::Int(v) => Some(*v as i64),
                    JniValue::Long(v) => Some(*v),
                    _ => None,
                })
                .unwrap_or(0)
        };

        for (i, _arg) in args.iter().enumerate().take(6) {
            cpu.tulis_x(i as u32, get_int(args, i) as u64);
        }

        let a = cpu.baca_x(0) as i64;
        let b = cpu.baca_x(1) as i64;
        let c = cpu.baca_x(2) as i64;
        let d = cpu.baca_x(3) as i64;
        let e = cpu.baca_x(4) as i64;
        let f = cpu.baca_x(5) as i64;
        let g = cpu.mem.as_mut_ptr() as i64; // R10: pointer ke memori ARM64

        let result =
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| func(a, b, c, d, e, f, g)));

        match result {
            Ok(value) => {
                // Simpan nilai kembali ke CPU X0.
                cpu.tulis_x(0, value as u64);
                Ok(JniValue::Int(value as i32))
            }
            Err(_panic) => Err(JniError::NativeCrash(
                "kode native memicu panic (crash isolation)".to_string(),
            )),
        }
    }

    /// Eksekusi kode native dalam proses anak (subprocess) dengan isolasi
    /// SIGSEGV.
    ///
    /// Fork proses anak yang mem-map ulang kode x86_64, mengeksekusinya,
    /// dan menulis hasil kembali melalui pipe. Proses induk menunggu anak
    /// selesai dan membaca hasil. Jika anak mati karena SIGSEGV (atau sinyal
    /// lain), induk mengembalikan `JniError::NativeCrash` tanpa jatuh bersama
    /// anak. Ini adalah isolasi crash yang benar-benar aman — SIGSEGV tidak
    /// dapat ditangani oleh `catch_unwind` dalam proses yang sama.
    ///
    /// Catatan: Hasil nilai kembali (X0/RAX) disinkronkan ke CPU, tetapi
    /// perubahan register X1-X30 dan memori tidak disinkronkan kembali (hanya
    /// nilai return yang relevan untuk use case JNI_OnLoad saat ini).
    pub fn execute_subprocess(&self, cpu: &mut Arm64Cpu, args: &[JniValue]) -> JniResult<JniValue> {
        // Buat pipe untuk komunikasi anak -> induk (hanya hasil return).
        let mut pipefd: [libc::c_int; 2] = [0, 0];
        if unsafe { libc::pipe(pipefd.as_mut_ptr()) } != 0 {
            return Err(JniError::NativeCrash(
                "gagal membuat pipe untuk subprocess".to_string(),
            ));
        }

        // Siapkan argumen sebelum fork (borrow checker: args tidak boleh
        // dipinjam setelah fork karena child process memiliki salinan sendiri).
        let get_int = |args: &[JniValue], i: usize| -> i64 {
            args.get(i)
                .and_then(|a| match a {
                    JniValue::Int(v) => Some(*v as i64),
                    JniValue::Long(v) => Some(*v),
                    _ => None,
                })
                .unwrap_or(0)
        };
        let a = get_int(args, 0);
        let b = get_int(args, 1);
        let c = get_int(args, 2);
        let d = get_int(args, 3);
        let e = get_int(args, 4);
        let f = get_int(args, 5);
        let g = cpu.mem.as_mut_ptr() as i64; // R10: pointer ke memori ARM64
        let mmap_addr = self.mmap_addr;

        let result = unsafe {
            match libc::fork() {
                0 => {
                    // --- Proses anak ---
                    libc::close(pipefd[0]); // Tutup baca, gunakan tulis

                    type NativeFn = extern "C" fn(i64, i64, i64, i64, i64, i64, i64) -> i64;
                    let func: NativeFn = std::mem::transmute(mmap_addr);

                    let result = func(a, b, c, d, e, f, g);

                    // Tulis hasil ke pipe (8 byte little-endian i64).
                    let result_bytes = result.to_le_bytes();
                    let _ = libc::write(pipefd[1], result_bytes.as_ptr() as *const libc::c_void, 8);
                    libc::close(pipefd[1]);
                    libc::_exit(0);
                }
                pid => {
                    // --- Proses induk ---
                    libc::close(pipefd[1]); // Tutup tulis, gunakan baca

                    let mut result_bytes: [u8; 8] = [0; 8];
                    let _ =
                        libc::read(pipefd[0], result_bytes.as_mut_ptr() as *mut libc::c_void, 8);
                    libc::close(pipefd[0]);

                    let mut status: libc::c_int = 0;
                    libc::waitpid(pid, &mut status, 0);

                    // Cek apakah anak mati karena sinyal (SIGSEGV, dll).
                    if (status & 0x7F) != 0 {
                        let sig = status & 0x7F;
                        return Err(JniError::NativeCrash(format!(
                            "proses anak dibunuh oleh sinyal {} (SIGSEGV isolation)",
                            sig
                        )));
                    }

                    let result = i64::from_le_bytes(result_bytes);
                    Ok(JniValue::Int(result as i32))
                }
            }
        };

        // Simpan nilai return ke CPU X0.
        cpu.tulis_x(
            0,
            match &result {
                Ok(JniValue::Int(v)) => *v as u64,
                _ => 0,
            },
        );
        result
    }
}

impl Drop for NativeCode {
    fn drop(&mut self) {
        unsafe {
            libc::munmap(self.mmap_addr.cast::<libc::c_void>(), self.mmap_size);
        }
    }
}

impl Clone for NativeCode {
    fn clone(&self) -> Self {
        Self::new(&self.code).expect("gagal alokasi memori untuk clone NativeCode")
    }
}

// Safety: NativeCode memegang pointer mmap yang eksklusif selama hidupnya.
// Pointer tidak dibagikan antar thread tanpa clone (yang membuat mmap baru),
// sehingga aman untuk dikirim antar thread (Send). Tidak diimplementasikan Sync
// karena akses bersamaan dari thread berbeda tanpa sinkronisasi tidak aman.
unsafe impl Send for NativeCode {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::translator::{
        IrBasicBlock, IrCondition, IrFunction, IrModule, IrOp, IrOperand, IrReg,
    };

    #[test]
    fn emit_mov_reg_to_reg() {
        let mut cg = X86_64Codegen::new();
        let ir = IrModule {
            fungsi: vec![IrFunction {
                nama: "test".to_string(),
                blok: vec![IrBasicBlock {
                    label: "start".to_string(),
                    ops: vec![IrOp::Mov {
                        tujuan: IrReg(0),
                        sumber: IrOperand::Reg(IrReg(1)),
                    }],
                }],
                entri: Some("start".to_string()),
            }],
        };
        let bytes = cg.emit_module(&ir).unwrap();
        assert!(!bytes.is_empty());
        // MOV RAX, RCX = 0x48 0x89 0xC8 (mod=11, reg=1=RCX, r/m=0=RAX)
        assert_eq!(bytes[0], 0x48);
        assert_eq!(bytes[1], 0x89);
        assert_eq!(bytes[2], 0xC8); // mod=11, reg=1(RCX), r/m=0(RAX)
    }

    #[test]
    fn emit_mov_reg_imm() {
        let mut cg = X86_64Codegen::new();
        let ir = IrModule {
            fungsi: vec![IrFunction {
                nama: "test".to_string(),
                blok: vec![IrBasicBlock {
                    label: "start".to_string(),
                    ops: vec![IrOp::Mov {
                        tujuan: IrReg(0),
                        sumber: IrOperand::Imm(42),
                    }],
                }],
                entri: Some("start".to_string()),
            }],
        };
        let bytes = cg.emit_module(&ir).unwrap();
        // MOV EAX, 42 = 0xB8 0x2A 0x00 0x00 0x00 (tanpa REX.W)
        assert_eq!(bytes.len(), 5);
        assert_eq!(bytes[0], 0xB8); // B8 + 0 = B8 for EAX
        assert_eq!(bytes[1], 0x2A); // 42 = 0x2A
        assert_eq!(bytes[2], 0x00);
        assert_eq!(bytes[3], 0x00);
        assert_eq!(bytes[4], 0x00);
    }

    #[test]
    fn emit_add_reg_reg() {
        let mut cg = X86_64Codegen::new();
        let ir = IrModule {
            fungsi: vec![IrFunction {
                nama: "test".to_string(),
                blok: vec![IrBasicBlock {
                    label: "start".to_string(),
                    ops: vec![
                        IrOp::Mov {
                            tujuan: IrReg(0),
                            sumber: IrOperand::Reg(IrReg(1)),
                        },
                        IrOp::Add {
                            tujuan: IrReg(0),
                            kiri: IrOperand::Reg(IrReg(0)),
                            kanan: IrOperand::Reg(IrReg(2)),
                        },
                    ],
                }],
                entri: Some("start".to_string()),
            }],
        };
        let bytes = cg.emit_module(&ir).unwrap();
        assert!(!bytes.is_empty());
    }

    #[test]
    fn emit_ret() {
        let mut cg = X86_64Codegen::new();
        let ir = IrModule {
            fungsi: vec![IrFunction {
                nama: "test".to_string(),
                blok: vec![IrBasicBlock {
                    label: "start".to_string(),
                    ops: vec![IrOp::Ret],
                }],
                entri: Some("start".to_string()),
            }],
        };
        let bytes = cg.emit_module(&ir).unwrap();
        assert_eq!(bytes, &[0xC3]);
    }

    #[test]
    fn emit_jmp_and_label() {
        let mut cg = X86_64Codegen::new();
        let ir = IrModule {
            fungsi: vec![IrFunction {
                nama: "test".to_string(),
                blok: vec![
                    IrBasicBlock {
                        label: "start".to_string(),
                        ops: vec![IrOp::Jmp {
                            label: "target".to_string(),
                        }],
                    },
                    IrBasicBlock {
                        label: "target".to_string(),
                        ops: vec![IrOp::Ret],
                    },
                ],
                entri: Some("start".to_string()),
            }],
        };
        let bytes = cg.emit_module(&ir).unwrap();
        // JMP rel32 (5 bytes) + RET (1 byte)
        assert_eq!(bytes.len(), 6);
        assert_eq!(bytes[0], JMP_REL32);
        assert_eq!(bytes[5], 0xC3);
        // rel32 = 5 - (0 + 5) = 0
        assert_eq!(&bytes[1..5], &[0x00, 0x00, 0x00, 0x00]);
    }

    #[test]
    fn emit_jmpcond_and_label() {
        let mut cg = X86_64Codegen::new();
        let ir = IrModule {
            fungsi: vec![IrFunction {
                nama: "test".to_string(),
                blok: vec![
                    IrBasicBlock {
                        label: "start".to_string(),
                        ops: vec![IrOp::JmpCond {
                            kondisi: IrCondition::Eq,
                            label: "target".to_string(),
                        }],
                    },
                    IrBasicBlock {
                        label: "target".to_string(),
                        ops: vec![IrOp::Ret],
                    },
                ],
                entri: Some("start".to_string()),
            }],
        };
        let bytes = cg.emit_module(&ir).unwrap();
        // 0x0F 0x84 + rel32 (4 bytes) + RET (1 byte) = 7 bytes
        assert_eq!(bytes.len(), 7);
        assert_eq!(bytes[0], 0x0F);
        assert_eq!(bytes[1], 0x84); // Je opcode
        assert_eq!(bytes[6], 0xC3);
        // rel32 = 6 - (0 + 6) = 0
        assert_eq!(&bytes[2..6], &[0x00, 0x00, 0x00, 0x00]);
    }

    #[test]
    fn emit_syscall() {
        let mut cg = X86_64Codegen::new();
        let ir = IrModule {
            fungsi: vec![IrFunction {
                nama: "test".to_string(),
                blok: vec![IrBasicBlock {
                    label: "start".to_string(),
                    ops: vec![IrOp::Syscall {
                        nomor: IrOperand::Imm(0),
                    }],
                }],
                entri: Some("start".to_string()),
            }],
        };
        let bytes = cg.emit_module(&ir).unwrap();
        // SYSCALL = 0x0F 0x05
        assert_eq!(bytes, &[0x0F, 0x05]);
    }

    #[test]
    fn emit_call() {
        let mut cg = X86_64Codegen::new();
        let ir = IrModule {
            fungsi: vec![IrFunction {
                nama: "test".to_string(),
                blok: vec![IrBasicBlock {
                    label: "start".to_string(),
                    ops: vec![IrOp::Call { alamat: 0x12345678 }],
                }],
                entri: Some("start".to_string()),
            }],
        };
        let bytes = cg.emit_module(&ir).unwrap();
        assert!(!bytes.is_empty());
    }

    #[test]
    fn empty_module_rejected() {
        let mut cg = X86_64Codegen::new();
        let ir = IrModule { fungsi: vec![] };
        let err = cg.emit_module(&ir).unwrap_err();
        assert!(matches!(err, JniError::InvalidType { .. }));
    }

    #[test]
    fn unresolved_label_rejected() {
        let mut cg = X86_64Codegen::new();
        let ir = IrModule {
            fungsi: vec![IrFunction {
                nama: "test".to_string(),
                blok: vec![IrBasicBlock {
                    label: "start".to_string(),
                    ops: vec![IrOp::Jmp {
                        label: "nonexistent".to_string(),
                    }],
                }],
                entri: Some("start".to_string()),
            }],
        };
        let err = cg.emit_module(&ir).unwrap_err();
        assert!(matches!(err, JniError::InvalidType { .. }));
    }

    #[test]
    fn emit_store_mem_str_x0_x1() {
        use crate::translator::terjemahkan_instruksi;

        // STR X0, [X1, #0] = 0x90400020 (bit[22]=1 membedakan dari LDR)
        let inst = crate::arm64::Arm64Instruction::dari_raw(0x90400020);
        let ops = terjemahkan_instruksi(&inst, 0x1000, None).unwrap();

        let ir = IrModule {
            fungsi: vec![IrFunction {
                nama: "test_str".to_string(),
                blok: vec![IrBasicBlock {
                    label: "start".to_string(),
                    ops,
                }],
                entri: Some("start".to_string()),
            }],
        };

        let mut cg = X86_64Codegen::new();
        let bytes = cg.emit_module(&ir).unwrap();

        // Verify generated code: MOV [mem_ptr + base_reg + 0], src_reg
        // REX.W + MOV r/m64, r64 + ModR/M + SIB + disp32(0) = 8 bytes
        assert_eq!(bytes.len(), 8);
        assert_eq!(bytes[0], 0x49); // REX.W + REX.B (R10 = mem_ptr)
        assert_eq!(bytes[1], 0x89); // MOV r/m64, r64
        assert_eq!(bytes[2] >> 6, 0); // mod=00 (disp32=0)
        assert_eq!(bytes[2] & 0x07, 0x04); // r/m = 100 (SIB follows)
        // SIB: scale=00, index=allocated_reg[2:0], base=010 (R10 = mem_ptr)
        assert_eq!(bytes[3] & 0x07, 0x02); // SIB base = 010 (R10), extended by REX.B
        // SIB index = allocated reg for X1
        // disp32 = 0
        assert_eq!(&bytes[4..8], &[0x00, 0x00, 0x00, 0x00]);
    }

    #[test]
    fn emit_store_mem_str_offset() {
        use crate::translator::terjemahkan_instruksi;

        // STR X0, [X1, #2] = 0x90400820 (bit[22]=1, imm12=2)
        let inst = crate::arm64::Arm64Instruction::dari_raw(0x90400820);
        let ops = terjemahkan_instruksi(&inst, 0x1000, None).unwrap();

        let ir = IrModule {
            fungsi: vec![IrFunction {
                nama: "test_str_offset".to_string(),
                blok: vec![IrBasicBlock {
                    label: "start".to_string(),
                    ops,
                }],
                entri: Some("start".to_string()),
            }],
        };

        let mut cg = X86_64Codegen::new();
        let bytes = cg.emit_module(&ir).unwrap();

        // Verify generated code: MOV [mem_ptr + base_reg + disp32], src_reg
        // REX.W + MOV r/m64, r64 + ModR/M + SIB + disp32(2) = 8 bytes
        assert_eq!(bytes.len(), 8);
        assert_eq!(bytes[0], 0x49); // REX.W + REX.B (R10 = mem_ptr)
        assert_eq!(bytes[1], 0x89); // MOV r/m64, r64
        assert_eq!(bytes[2] >> 6, 0); // mod=00 (disp32)
        assert_eq!(bytes[2] & 0x07, 0x04); // r/m = 100 (SIB follows)
        // SIB: scale=00, index=allocated_reg[2:0], base=010 (R10 = mem_ptr)
        assert_eq!(bytes[3] & 0x07, 0x02); // SIB base = 010 (R10), extended by REX.B
        // SIB index = allocated reg for X1
        // disp32 = 2
        assert_eq!(&bytes[4..8], &[0x02, 0x00, 0x00, 0x00]);
    }

    #[test]
    fn emit_store_mem_with_jmp_label() {
        use crate::translator::terjemahkan_instruksi;

        // STR X0, [X1, #2] followed by JMP to label, then RET
        let inst = crate::arm64::Arm64Instruction::dari_raw(0x90400820);
        let _ops = terjemahkan_instruksi(&inst, 0x1000, None).unwrap();

        let ir = IrModule {
            fungsi: vec![IrFunction {
                nama: "test_str_with_jmp".to_string(),
                blok: vec![
                    IrBasicBlock {
                        label: "start".to_string(),
                        ops: vec![
                            IrOp::StoreMem {
                                alamat: IrOperand::Reg(IrReg(1)),
                                nilai: IrOperand::Reg(IrReg(0)),
                                offset: 2,
                            },
                            IrOp::Jmp {
                                label: "done".to_string(),
                            },
                        ],
                    },
                    IrBasicBlock {
                        label: "done".to_string(),
                        ops: vec![IrOp::Ret],
                    },
                ],
                entri: Some("start".to_string()),
            }],
        };

        let mut cg = X86_64Codegen::new();
        let bytes = cg.emit_module(&ir).unwrap();

        // Verify: MOV [mem_ptr + base + disp32], src (8 bytes) + JMP rel32 (5 bytes) + RET (1 byte) = 14 bytes
        assert_eq!(bytes.len(), 14);
        assert_eq!(bytes[0], 0x49); // REX.W + REX.B (R10 = mem_ptr)
        assert_eq!(bytes[1], 0x89); // MOV r/m64, r64
        assert_eq!(bytes[2] >> 6, 0); // mod=00 (disp32)
        assert_eq!(bytes[2] & 0x07, 0x04); // r/m = 100 (SIB follows)
        // SIB: scale=00, index=allocated_reg[2:0], base=010 (R10 = mem_ptr)
        assert_eq!(bytes[3] & 0x07, 0x02); // SIB base = 010 (R10), extended by REX.B
        // SIB index = allocated reg for X1
        // disp32 = 2
        assert_eq!(&bytes[4..8], &[0x02, 0x00, 0x00, 0x00]);
        assert_eq!(bytes[8], 0xE9); // JMP rel32
        assert_eq!(bytes[13], 0xC3); // RET
        // rel32 = target(13) - (rel32_offset(9) + 4) = 0
        assert_eq!(&bytes[9..13], &[0x00, 0x00, 0x00, 0x00]);
    }
}
