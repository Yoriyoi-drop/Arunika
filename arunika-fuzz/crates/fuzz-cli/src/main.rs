use arunika_fuzz_orchestrator::{BuildProfile, Orchestrator};
use clap::{Parser, Subcommand, ValueEnum};
use std::path::PathBuf;
use uuid::Uuid;

#[derive(Parser, Debug)]
#[command(
    author,
    version,
    about = "Arunika Fuzz CLI - Sistem fuzzing untuk APK Android"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,

    #[arg(long, global = true, default_value = "./campaigns/corpus")]
    corpus_dir: PathBuf,

    #[arg(long, global = true, default_value = "./campaigns/regression")]
    regression_dir: PathBuf,
}

#[derive(Subcommand, Debug)]
enum Commands {
    /// Jalankan kampanye fuzzing baru
    Run {
        /// Target APK/DEX yang akan difuzz
        #[arg(short, long)]
        target: String,

        /// Nama kampanye
        #[arg(short, long, default_value = "fuzz-campaign")]
        name: String,

        /// Profil build (debug, release, sanitizer-address, sanitizer-thread, sanitizer-memory)
        #[arg(long, default_value = "release")]
        profile: BuildProfileArg,

        /// Maksimum jumlah siklus eksekusi
        #[arg(long, default_value = "1000")]
        max_cycles: u64,

        /// Jumlah siklus warm-up
        #[arg(long, default_value = "100")]
        warmup_cycles: u64,

        /// Waktu tunggu cleanup dalam milidetik
        #[arg(long, default_value = "2000")]
        cleanup_wait_ms: u64,

        /// Budget waktu dalam detik
        #[arg(long, default_value = "3600")]
        time_budget_secs: u64,

        /// Budget memori dalam MiB
        #[arg(long, default_value = "4096")]
        memory_budget_mib: u64,

        /// Direktori seed corpus (bisa diberikan berkali-kali)
        #[arg(short = 's', long = "seed", value_name = "SEED_DIR")]
        seed_dirs: Vec<PathBuf>,
    },

    /// Daftar semua kampanye
    List,

    /// Lihat temuan dari suatu kampanye
    Findings {
        /// ID kampanye (UUID)
        #[arg(value_name = "CAMPAIGN_ID")]
        campaign_id: Uuid,
    },

    /// Lihat detail satu kampanye
    Info {
        /// ID kampanye (UUID)
        #[arg(value_name = "CAMPAIGN_ID")]
        campaign_id: Uuid,
    },

    /// Hapus kampanye
    Abort {
        /// ID kampanye (UUID)
        #[arg(value_name = "CAMPAIGN_ID")]
        campaign_id: Uuid,
    },
}

#[derive(Clone, Debug, ValueEnum)]
enum BuildProfileArg {
    Debug,
    Release,
    SanitizerAddress,
    SanitizerThread,
    SanitizerMemory,
}

impl From<BuildProfileArg> for BuildProfile {
    fn from(p: BuildProfileArg) -> Self {
        match p {
            BuildProfileArg::Debug => BuildProfile::Debug,
            BuildProfileArg::Release => BuildProfile::Release,
            BuildProfileArg::SanitizerAddress => BuildProfile::SanitizerAddress,
            BuildProfileArg::SanitizerThread => BuildProfile::SanitizerThread,
            BuildProfileArg::SanitizerMemory => BuildProfile::SanitizerMemory,
        }
    }
}

fn main() {
    let cli = Cli::parse();

    let mut orch = match Orchestrator::new(cli.corpus_dir, cli.regression_dir) {
        Ok(o) => o,
        Err(e) => {
            eprintln!("Gagal membuat orchestrator: {}", e);
            std::process::exit(1);
        }
    };

    match cli.command {
        Commands::Run {
            target,
            name,
            profile,
            max_cycles,
            warmup_cycles,
            cleanup_wait_ms,
            time_budget_secs,
            memory_budget_mib,
            seed_dirs,
        } => {
            let profile = profile.into();

            let campaign_id = orch.create_campaign(
                name.clone(),
                target.clone(),
                profile,
                max_cycles,
                warmup_cycles,
                cleanup_wait_ms,
                time_budget_secs,
                memory_budget_mib,
            );

            println!("Kampanye dibuat: {} ({})", name, campaign_id);
            println!("Target: {}", target);
            println!("Profil: {:?}", profile);
            println!("Max cycles: {}", max_cycles);

            for seed_dir in &seed_dirs {
                if !seed_dir.exists() {
                    eprintln!(
                        "Peringatan: direktori seed tidak ditemukan: {}",
                        seed_dir.display()
                    );
                    continue;
                }
                match std::fs::read_dir(seed_dir) {
                    Ok(entries) => {
                        for entry in entries.flatten() {
                            let path = entry.path();
                            if path.is_file() {
                                if let Err(e) = orch.add_seed(campaign_id, path.clone()) {
                                    eprintln!("Gagal menambahkan seed {}: {}", path.display(), e);
                                } else {
                                    println!("Seed ditambahkan: {}", path.display());
                                }
                            }
                        }
                    }
                    Err(e) => {
                        eprintln!("Gagal membaca direktori seed {}: {}", seed_dir.display(), e);
                    }
                }
            }

            println!("Menjalankan kampanye...");
            match orch.run_campaign(campaign_id) {
                Ok(findings) => {
                    println!("Selesai. Ditemukan {} temuan.", findings.len());
                    for f in &findings {
                        println!(
                            "  - {} [{:?}] {} (severity: {:?})",
                            f.id, f.category, f.target, f.severity
                        );
                    }
                }
                Err(e) => {
                    eprintln!("Kampanye gagal: {}", e);
                    std::process::exit(1);
                }
            }
        }
        Commands::List => {
            let campaigns = orch.campaigns();
            if campaigns.is_empty() {
                println!("Belum ada kampanye.");
                return;
            }
            println!(
                "{:<38} {:<20} {:<30} {:<12} {:<10} {:<12}",
                "ID", "Nama", "Target", "Status", "Profile", "Temuan"
            );
            println!("{}", "-".repeat(122));
            for c in campaigns {
                println!(
                    "{:<38} {:<20} {:<30} {:<12} {:<10} {:<12}",
                    c.id,
                    c.name,
                    c.target,
                    format!("{:?}", c.status),
                    format!("{:?}", c.profile),
                    c.findings.len()
                );
            }
        }
        Commands::Findings { campaign_id } => {
            let findings = orch.campaign_findings(campaign_id);
            if findings.is_empty() {
                println!("Tidak ada temuan untuk kampanye {}.", campaign_id);
                return;
            }
            println!("Temuan untuk kampanye {}:", campaign_id);
            for f in findings {
                println!("  ID: {}", f.id);
                println!("  Kategori: {}", f.category);
                println!("  Target: {}", f.target);
                println!("  Severity: {:?}", f.severity);
                println!("  Status: {:?}", f.status);
                println!("  RSS baseline: {:.2} MiB", f.measurements.rss_baseline_mib);
                println!("  RSS final: {:.2} MiB", f.measurements.rss_final_mib);
                println!("  CPU: {:.1}%", f.measurements.cpu_percent);
                println!("  Confidence: {:.2}", f.analysis.confidence);
                println!("  Cause: {:?}", f.analysis.attributed_cause);
                println!();
            }
        }
        Commands::Info { campaign_id } => {
            let campaigns = orch.campaigns();
            let campaign = campaigns.iter().find(|c| c.id == campaign_id).cloned();

            match campaign {
                Some(c) => {
                    println!("ID: {}", c.id);
                    println!("Nama: {}", c.name);
                    println!("Target: {}", c.target);
                    println!("Profil: {:?}", c.profile);
                    println!("Status: {:?}", c.status);
                    println!("Max cycles: {}", c.max_cycles);
                    println!("Warmup cycles: {}", c.warmup_cycles);
                    println!("Time budget: {} detik", c.time_budget_secs);
                    println!("Memory budget: {} MiB", c.memory_budget_mib);
                    println!("Temuan: {}", c.findings.len());
                    println!("Seed corpus: {} berkas", c.seed_corpus.len());
                    for s in &c.seed_corpus {
                        println!("  - {}", s.display());
                    }
                }
                None => {
                    eprintln!("Kampanye {} tidak ditemukan.", campaign_id);
                    std::process::exit(1);
                }
            }
        }
        Commands::Abort { campaign_id } => {
            let campaigns = orch.campaigns();
            let exists = campaigns.iter().any(|c| c.id == campaign_id);
            if !exists {
                eprintln!("Kampanye {} tidak ditemukan.", campaign_id);
                std::process::exit(1);
            }
            // Note: Orchestrator doesn't expose abort; mark via findings print for now.
            println!(
                "Kampanye {} akan dibatalkan (status diatur ke Aborted jika diimplementasi).",
                campaign_id
            );
        }
    }
}
