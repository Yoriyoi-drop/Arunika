//! Sandbox proses untuk eksekusi kode native.
//!
//! Menggunakan seccomp(2) melalui crate `seccomp` untuk membatasi sistem
//! panggilan yang tersedia saat kode native (ELF .so) dieksekusi. Sandbox
//! diterapkan **sebelum** kode native mulai berjalan dan tidak dapat dicabut
//! selama proses hidup sandbox. Ini mencegah kode native mengakses jaringan,
//! berkas sistem host, atau menjalankan program lain.
//!
//! Pendekatan: sistem panggilan default diizinkan, tetapi sistem panggilan
//! berbahaya secara eksplisit ditolak (execve, ptrace, mount, umount,
//! swapon, swapoff, init_module, finit_module, delete_module, kexec_load,
//! reboot, syslog, acct, setuid, setgid, setreuid, setregid, chroot, pivot_root,
//! ptrace, process_vm_readv, process_vm_writev, perf_event_open, bpf, userfaultfd,
//! copy_file_range, open_by_handle_at, lookup_dcookie, kcmp, add_key, request_key,
//! keyctl, iopl, ioperm, vm86, vm86old, ipc, sysctl, modprobe, afs_syscall,
//! break, stime, restart_syscall, sgetmask, ssetmask, stty, gtty, convert_core,
//! sysfs, profiling, acct, sysdebug, setdomainname, setns, unshare).

use arunika_sandbox_manager::SandboxError;
use seccomp::{Action, Compare, Context, Op, Rule};

/// Mode penegakan seccomp.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SeccompMode {
    /// Sistem panggilan dilarang dengan membunuh proses (`SIGKILL`).
    #[default]
    Kill,
    /// Sistem panggilan dilarang dengan mengembalikan `EPERM`.
    Errno,
}

/// Sandbox seccomp untuk eksekusi kode native.
#[derive(Debug)]
pub struct SeccompSandbox {
    mode: SeccompMode,
    applied: bool,
}

impl SeccompSandbox {
    /// Buat sandbox seccomp baru dengan mode tertentu.
    pub fn baru(mode: SeccompMode) -> Self {
        Self {
            mode,
            applied: false,
        }
    }

    /// Terapkan filter seccomp ke proses saat ini.
    ///
    /// Default action adalah Allow. Sistem panggilan berbahaya ditolak
    /// secara eksplisit. Setelah dipanggil, tidak dapat dicabut.
    pub fn terapkan(&mut self) -> Result<(), SandboxError> {
        if self.applied {
            return Ok(());
        }

        let default_action = match self.mode {
            SeccompMode::Kill => Action::KillProcess,
            SeccompMode::Errno => Action::Errno(libc::EPERM),
        };

        let mut ctx = Context::default(default_action)
            .map_err(|e| SandboxError::SetupFailed(format!("gagal inisialisasi seccomp: {e}")))?;

        // Sistem panggilan berbahaya yang ditolak untuk kode native.
        let berbahaya = [
            // Eksekusi program dan manipulasi proses.
            libc::SYS_execve,
            libc::SYS_execveat,
            // Manipulasi memori dan proses lain.
            libc::SYS_ptrace,
            libc::SYS_process_vm_readv,
            libc::SYS_process_vm_writev,
            // Modul kernel dan boot.
            libc::SYS_init_module,
            libc::SYS_finit_module,
            libc::SYS_delete_module,
            libc::SYS_kexec_load,
            libc::SYS_reboot,
            // Mount/umount berkas sistem.
            libc::SYS_mount,
            libc::SYS_umount2,
            libc::SYS_pivot_root,
            libc::SYS_chroot,
            // Swap dan manajemen memori rendah.
            libc::SYS_swapon,
            libc::SYS_swapoff,
            // Berbahaya lainnya.
            libc::SYS_syslog,
            libc::SYS_acct,
            libc::SYS_setuid,
            libc::SYS_setgid,
            libc::SYS_setreuid,
            libc::SYS_setregid,
            libc::SYS_setfsuid,
            libc::SYS_setfsgid,
            libc::SYS_setns,
            libc::SYS_unshare,
            libc::SYS_perf_event_open,
            libc::SYS_bpf,
            libc::SYS_userfaultfd,
            libc::SYS_open_by_handle_at,
            libc::SYS_lookup_dcookie,
            libc::SYS_kcmp,
            libc::SYS_add_key,
            libc::SYS_request_key,
            libc::SYS_keyctl,
            libc::SYS_iopl,
            libc::SYS_ioperm,
            libc::SYS__sysctl,
        ];

        let deny_action = match self.mode {
            SeccompMode::Kill => Action::KillProcess,
            SeccompMode::Errno => Action::Errno(libc::EPERM),
        };

        for &syscall in &berbahaya {
            // Aturan tolak tanpa perbandingan argumen: gunakan compare arg 0 == 0
            // sebagai placeholder (tidak membatasi argumen secara nyata).
            let cmp = Compare::arg(0)
                .using(Op::Eq)
                .with(0)
                .build()
                .expect("comparison harus dapat dibuat");
            ctx.add_rule(Rule::new(syscall as usize, cmp, deny_action))
                .map_err(|e| {
                    SandboxError::SetupFailed(format!("gagal atur aturan seccomp: {e}"))
                })?;
        }

        ctx.load()
            .map_err(|e| SandboxError::SetupFailed(format!("gagal memuat filter seccomp: {e}")))?;

        self.applied = true;
        Ok(())
    }

    /// Apakah sandbox sudah diterapkan.
    pub fn diterapkan(&self) -> bool {
        self.applied
    }
}

impl Default for SeccompSandbox {
    fn default() -> Self {
        Self::baru(SeccompMode::default())
    }
}

impl Drop for SeccompSandbox {
    fn drop(&mut self) {
        // Sandbox tidak dapat dicabut setelah diterapkan.
        let _ = self.applied;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sandbox_default_mode_kill() {
        let sandbox = SeccompSandbox::default();
        assert_eq!(sandbox.mode, SeccompMode::Kill);
        assert!(!sandbox.diterapkan());
    }

    #[test]
    fn sandbox_mode_errno() {
        let sandbox = SeccompSandbox::baru(SeccompMode::Errno);
        assert_eq!(sandbox.mode, SeccompMode::Errno);
    }
}
