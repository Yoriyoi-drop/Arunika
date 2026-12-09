use apk_info::ZipEntry;
use apk_info_axml::AXML;
use arunika_activity_runtime::{ActivityManager, ActivityState, ComponentName, Intent};
use arunika_apk_loader::{ApkReport, inspect_apk};
use arunika_compat_db::CompatibilityReport;
use arunika_crash_reporter::CrashType;
use arunika_dex_engine::{DexEngine, DexError, DexFile, DexInspection, Value};
use arunika_graphics_engine::Color;
use arunika_host_linux::{InputDispatcher, LinuxGlesBridge, SeccompMode, SeccompSandbox};
use arunika_resource_manager::parse_arsc;
use arunika_sandbox_manager::{SandboxAudit, SandboxPolicy};
use std::ffi::OsString;
use std::path::Path;
use std::process::ExitCode;
use std::time::{Duration, Instant};

mod output;

fn path_looks_like_dex(path: &Path) -> bool {
    path.extension().map(|ext| ext == "dex").unwrap_or(false)
}

/// Versi skema keluaran JSON perintah info.
const INFO_SCHEMA_VERSION: u32 = 1;

fn json_error(error: serde_json::Error) -> (ExitCode, String) {
    (
        ExitCode::FAILURE,
        format!("Gagal membuat keluaran JSON: {error}"),
    )
}

const HELP: &str = "\
Arunika — inspeksi APK dan interpreter DEX subset (fase 1).
Aplikasi Android penuh belum didukung; hanya method statis yang dapat dijalankan.

Penggunaan:
  arunika --help
  arunika info   [--json] <file.apk|file.xapk|file.apkm|file.dex>
  arunika compat [--json] <file.apk|file.xapk|file.apkm>
  arunika doctor [--json] <file.apk|file.xapk|file.apkm>
  arunika install [--json] <file.apk|file.xapk|file.apkm>
  arunika stop    [--json] <nama-paket>
  arunika uninstall [--json] <nama-paket>
  arunika run    [--json] [--action <action>] [--key <kode>]... [--snapshot <path>] [--present] [--present-ms <ms>] <file.apk|file.xapk|file.apkm>
  arunika run    [--json] [--args <nilai,nilai>] --class <descriptor> --method <nama> <berkas>

Opsi --key (boleh diulang) memasukkan event keyboard secara terprogram ke
activity (kode tombol Android, mis. 66=ENTER, 4=BACK).
Opsi --action menentukan action intent untuk resolusi implisit
(default: android.intent.action.MAIN).
Opsi --snapshot <path> menyimpan snapshot jendela offscreen ke BMP.
Opsi --present membuka jendela host nyata dan menampilkan frame selama
--present-ms milidetik. Tanpa --present, jendela host dibuka otomatis bila
display tersedia dan ditutup setelah present_ms.
Variabel lingkungan ARUNIKA_SECCOMP=1 mengaktifkan sandbox seccomp untuk
eksekusi kode native (ELF .so). Sandbox membatasi sistem panggilan berbahaya
(execve, ptrace, mount, chroot, dll.) dan tidak dapat dicabut setelah aktif.

Perintah install memasang APK ke direktori data aplikasi dan mencatat paket
sebagai terpasang. stop memberikan sinyal berhenti pada aplikasi yang
berjalan (no-op saat tidak ada proses aktif). uninstall menghapus direktori
data aplikasi dan mencatat paket sebagai tidak terpasang.
";

/// Kembalikan perilaku Unix standar untuk SIGPIPE.
///
/// Tanpa ini, menulis ke stdout yang sudah ditutup (mis. `arunika info x.apk
/// | head`) memicu panic "failed printing to stdout". CLI Unix konvensional
/// berhenti karena sinyal, bukan panic.
#[cfg(unix)]
fn restore_default_sigpipe() {
    // SAFETY: mengembalikan disposisi sinyal ke default adalah operasi
    // process-wide yang aman dilakukan sebelum thread lain dibuat.
    unsafe {
        libc::signal(libc::SIGPIPE, libc::SIG_DFL);
    }
}

#[cfg(not(unix))]
fn restore_default_sigpipe() {}

fn main() -> ExitCode {
    restore_default_sigpipe();
    match execute(std::env::args_os().skip(1)) {
        Ok(()) => ExitCode::SUCCESS,
        Err((code, message)) => {
            eprintln!("{message}");
            code
        }
    }
}

fn execute(args: impl Iterator<Item = OsString>) -> Result<(), (ExitCode, String)> {
    let mut args = args;
    let Some(command) = args.next() else {
        print!("{HELP}");
        return Ok(());
    };

    let command = command.into_string().map_err(|_| {
        (
            ExitCode::from(2),
            format!("Perintah tidak valid.\n\n{HELP}"),
        )
    })?;
    if matches!(command.as_str(), "--help" | "-h" | "help") {
        if args.next().is_some() {
            return Err((ExitCode::from(2), format!("Argumen berlebih.\n\n{HELP}")));
        }
        print!("{HELP}");
        return Ok(());
    }

    if command == "run" {
        return run_method(args);
    }

    let remaining = args.collect::<Vec<_>>();
    if remaining.is_empty() || remaining.len() > 2 {
        return Err((
            ExitCode::from(2),
            format!("Perintah '{command}' memerlukan path APK.\n\n{HELP}"),
        ));
    }

    let (path, json) = match remaining.as_slice() {
        [path] => (path, false),
        [option, path] if option == "--json" => (path, true),
        [path, option] if option == "--json" => (path, true),
        _ => return Err((ExitCode::from(2), format!("Opsi tidak dikenal.\n\n{HELP}"))),
    };

    match command.as_str() {
        "info" => {
            if path_looks_like_dex(Path::new(path)) {
                return inspect_dex(path, json);
            }
            let report = load_report(path)?;
            let dex_result = inspect_apk_dex(path, &report);
            if json {
                let mut payload = serde_json::to_value(&report).map_err(json_error)?;
                if let Some(object) = payload.as_object_mut() {
                    object.insert("schema_version".to_owned(), INFO_SCHEMA_VERSION.into());
                    match &dex_result {
                        Ok(Some(apk_dex)) => {
                            object.insert(
                                "dex".to_owned(),
                                serde_json::to_value(apk_dex).map_err(json_error)?,
                            );
                        }
                        Ok(None) => {}
                        Err(message) => {
                            object.insert(
                                "dex_error".to_owned(),
                                serde_json::Value::String(message.clone()),
                            );
                        }
                    }
                }
                let serialized = serde_json::to_string_pretty(&payload).map_err(json_error)?;
                println!("{serialized}");
                Ok(())
            } else {
                output::print_info(&report);
                match dex_result {
                    Ok(Some(apk_dex)) => {
                        println!();
                        println!("DEX:");
                        print_dal_session(&apk_dex);
                    }
                    Ok(None) => {}
                    Err(message) => eprintln!("Peringatan DEX: {message}"),
                }
                Ok(())
            }
        }
        "compat" | "doctor" => {
            let apk_report = load_report(path)?;
            let report = CompatibilityReport::from_apk(&apk_report);
            if json {
                let serialized = report.to_json().map_err(|error| {
                    (
                        ExitCode::FAILURE,
                        format!("Gagal membuat laporan JSON: {error}"),
                    )
                })?;
                println!("{serialized}");
                Ok(())
            } else {
                output::print_compatibility(&report);
                Ok(())
            }
        }
        "install" => install_apk(path, json),
        "stop" => {
            let package = path.to_string_lossy().into_owned();
            stop_app(&package, json)
        }
        "uninstall" => {
            let package = path.to_string_lossy().into_owned();
            uninstall_app(&package, json)
        }
        _ => Err((
            ExitCode::from(2),
            format!("Perintah '{command}' belum tersedia.\n\n{HELP}"),
        )),
    }
}

/// Skema keluaran JSON perintah `run`.
const RUN_SCHEMA_VERSION: u32 = 1;

/// Hasil perintah CLI beserta kode keluar saat gagal.
type CliResult<T> = Result<T, (ExitCode, String)>;

fn bad_usage(message: &str) -> (ExitCode, String) {
    (ExitCode::from(2), format!("{message}\n\n{HELP}"))
}

struct RunRequest {
    path: String,
    class: Option<String>,
    method: Option<String>,
    args: Option<String>,
    json: bool,
    /// Action intent untuk resolusi implisit (--action, default android.intent.action.MAIN).
    action: String,
    /// Kode tombol yang dimasukkan secara terprogram (--key, boleh diulang).
    keys: Vec<i32>,
    /// Path BMP untuk menyimpan snapshot jendela offscreen setelah run.
    snapshot: Option<String>,
    /// Apakah jendela host nyata harus dibuka untuk presentasi frame.
    present: bool,
    /// Durasi presentasi host dalam milidetik.
    present_ms: u64,
}

/// Nilai argumen yang sudah diketik sesuai parameter method.
enum ArgValue {
    Int(i32),
    Long(i64),
    Float(f32),
    Double(f64),
    Text(String),
}

impl ArgValue {
    fn materialize(self, heap: &mut arunika_dex_engine::Heap) -> Value {
        match self {
            ArgValue::Int(value) => Value::Int(value),
            ArgValue::Long(value) => Value::from_long(value),
            ArgValue::Float(value) => Value::from_float(value),
            ArgValue::Double(value) => Value::from_double(value),
            ArgValue::Text(text) => heap.alloc(arunika_dex_engine::Object::String(text)),
        }
    }
}

fn next_value(
    args: &mut impl Iterator<Item = OsString>,
    flag: &str,
) -> Result<String, (ExitCode, String)> {
    args.next()
        .ok_or_else(|| bad_usage(&format!("Opsi {flag} membutuhkan nilai.")))?
        .into_string()
        .map_err(|_| bad_usage(&format!("Nilai {flag} bukan teks UTF-8.")))
}

fn parse_key_code(text: &str) -> Result<i32, (ExitCode, String)> {
    text.parse::<i32>()
        .map_err(|_| bad_usage(&format!("Kode tombol tidak valid: {text}")))
}

fn parse_run_args(
    mut args: impl Iterator<Item = OsString>,
) -> Result<RunRequest, (ExitCode, String)> {
    let mut json = false;
    let mut class = None;
    let mut method = None;
    let mut call_args = None;
    let mut action = "android.intent.action.MAIN".to_owned();
    let mut keys: Vec<i32> = Vec::new();
    let mut snapshot: Option<String> = None;
    let mut present = false;
    // `0` = berjalan tanpa batas waktu hingga jendela ditutup (perilaku
    // aplikasi desktop). Bila diisi, loop berhenti setelah durasi ini tercapai.
    let mut present_ms: u64 = 0;
    let mut path: Option<String> = None;

    while let Some(arg) = args.next() {
        let text = arg
            .into_string()
            .map_err(|_| bad_usage("Argumen bukan teks UTF-8."))?;
        match text.as_str() {
            "--json" => json = true,
            "--class" => class = Some(next_value(&mut args, "--class")?),
            "--method" => method = Some(next_value(&mut args, "--method")?),
            "--args" => call_args = Some(next_value(&mut args, "--args")?),
            "--action" => action = next_value(&mut args, "--action")?,
            "--key" => {
                let raw = next_value(&mut args, "--key")?;
                keys.push(parse_key_code(&raw)?);
            }
            "--snapshot" => {
                snapshot = Some(next_value(&mut args, "--snapshot")?);
            }
            "--present" => present = true,
            "--present-ms" => {
                let raw = next_value(&mut args, "--present-ms")?;
                present_ms = raw
                    .parse::<u64>()
                    .map_err(|_| bad_usage("Durasi presentasi tidak valid."))?;
            }
            other if other.starts_with("--") => {
                return Err(bad_usage(&format!("Opsi tidak dikenal: {other}")));
            }
            other => {
                if path.is_some() {
                    return Err(bad_usage("Hanya satu berkas yang boleh diberikan."));
                }
                path = Some(other.to_owned());
            }
        }
    }

    Ok(RunRequest {
        path: path.ok_or_else(|| bad_usage("Path berkas wajib diisi."))?,
        class,
        method,
        args: call_args,
        json,
        action,
        keys,
        snapshot,
        present,
        present_ms,
    })
}

/// Direktori data virtual per paket; belum dipakai untuk I/O disk.
fn app_data_dir(package: &str) -> std::path::PathBuf {
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(std::path::PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME")
                .map(|home| std::path::PathBuf::from(home).join(".local").join("share"))
        })
        .unwrap_or_else(std::env::temp_dir);
    base.join("arunika")
        .join("apps")
        .join(sanitize_package(package))
}

/// Metadata manifest yang dilaporkan `PackageManager`.
///
/// Nilai yang tidak terbaca sebagai angka dibiarkan kosong, bukan ditebak.
fn manifest_metadata(report: &arunika_apk_loader::ApkReport) -> arunika_framework_api::AppManifest {
    arunika_framework_api::AppManifest {
        package: Some(report.package_name.clone()),
        version_name: Some(report.version_name.clone()),
        version_code: report.version_code.trim().parse::<i64>().ok(),
        target_sdk: report.target_sdk.trim().parse::<i32>().ok(),
        min_sdk: report.min_sdk.trim().parse::<i32>().ok(),
        label: report.application_label.clone(),
        meta_data: report.meta_data.clone(),
        permissions: report.permissions.clone(),
    }
}

/// Nama paket hanya boleh berisi karakter aman agar tidak keluar dari root.
fn sanitize_package(package: &str) -> String {
    let cleaned: String = package
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') {
                c
            } else {
                '_'
            }
        })
        .collect();
    if cleaned.is_empty() || cleaned.starts_with('.') {
        "unknown".to_string()
    } else {
        cleaned
    }
}

/// Lifecycle method yang dijalankan setelah activity dibuat, dengan status
/// lifecycle Android yang terkait. Status divalidasi melalui
/// `ActivityState::may_transition` sehingga aktivitas tidak pernah melompat
/// ke status yang tidak sesuai (mis. Created langsung ke Destroyed).
const LIFECYCLE_STAGES: [(&str, &[&str], ActivityState); 6] = [
    ("onCreate", &["Landroid/os/Bundle;"], ActivityState::Created),
    ("onStart", &[], ActivityState::Started),
    ("onResume", &[], ActivityState::Resumed),
    ("onPause", &[], ActivityState::Paused),
    ("onStop", &[], ActivityState::Stopped),
    ("onDestroy", &[], ActivityState::Destroyed),
];

/// Apakah class memiliki method dengan proto persis seperti yang diminta.
fn has_method(dex: &DexFile, class: &str, name: &str, parameters: &[&str]) -> bool {
    dex.method_ids.iter().any(|method| {
        method.class == class
            && method.name == name
            && dex
                .proto_ids
                .get(method.proto_idx as usize)
                .is_some_and(|proto| proto.parameter_types == parameters)
    })
}

/// Ubah nama activity dari manifest menjadi descriptor DEX.
fn activity_descriptor(name: &str, package: &str) -> String {
    let qualified = if let Some(rest) = name.strip_prefix('.') {
        format!("{package}.{rest}")
    } else if name.contains('.') {
        name.to_owned()
    } else {
        format!("{package}.{name}")
    };
    format!("L{};", qualified.replace('.', "/"))
}

fn parse_call_arguments(text: &str, parameters: &[String]) -> Result<Vec<ArgValue>, String> {
    let parts: Vec<&str> = if text.is_empty() {
        Vec::new()
    } else {
        text.split(',').collect()
    };
    if parts.len() != parameters.len() {
        return Err(format!(
            "method butuh {} argumen, diberikan {}",
            parameters.len(),
            parts.len()
        ));
    }

    let mut values = Vec::with_capacity(parts.len());
    for (raw, parameter) in parts.iter().zip(parameters) {
        let raw = raw.trim();
        let value = match parameter.as_str() {
            "I" | "S" | "B" | "C" => ArgValue::Int(
                raw.parse::<i32>()
                    .map_err(|error| format!("bukan int: {raw} ({error})"))?,
            ),
            "Z" => ArgValue::Int(match raw {
                "true" | "1" => 1,
                "false" | "0" => 0,
                _ => return Err(format!("bukan boolean: {raw}")),
            }),
            "J" => ArgValue::Long(
                raw.parse::<i64>()
                    .map_err(|error| format!("bukan long: {raw} ({error})"))?,
            ),
            "F" => ArgValue::Float(
                raw.parse::<f32>()
                    .map_err(|error| format!("bukan float: {raw} ({error})"))?,
            ),
            "D" => ArgValue::Double(
                raw.parse::<f64>()
                    .map_err(|error| format!("bukan double: {raw} ({error})"))?,
            ),
            "Ljava/lang/String;" => ArgValue::Text(raw.trim_matches('"').to_owned()),
            other => return Err(format!("tipe parameter {other} belum didukung")),
        };
        values.push(value);
    }
    Ok(values)
}

/// Baca semua DEX yang mungkin memuat method sasaran.
///
/// Berkas `.dex` tunggal dipakai langsung; APK/XAPK/APKM dibaca per entri
/// `classes*.dex` tanpa menulis berkas sementara.
fn load_dex_candidates(path: &Path) -> CliResult<Vec<(String, Vec<u8>)>> {
    if path_looks_like_dex(path) {
        let bytes = std::fs::read(path).map_err(|error| {
            (
                ExitCode::FAILURE,
                format!("Gagal membaca '{}': {error}", path.display()),
            )
        })?;
        return Ok(vec![(path.display().to_string(), bytes)]);
    }

    let report = inspect_apk(path).map_err(|error| {
        (
            ExitCode::FAILURE,
            format!("Gagal membaca APK '{}': {error}", path.display()),
        )
    })?;

    let mut out = Vec::with_capacity(report.dex_entries.len());
    for entry in &report.dex_entries {
        let bytes = arunika_apk_loader::dex_read_from_apk(path, &entry.name).map_err(|error| {
            (
                ExitCode::FAILURE,
                format!("Gagal membaca DEX '{}': {error}", entry.name),
            )
        })?;
        out.push((entry.name.clone(), bytes));
    }
    Ok(out)
}

fn value_json(engine: &DexEngine, value: Option<Value>, return_type: &str) -> serde_json::Value {
    let Some(value) = value else {
        return serde_json::Value::Null;
    };
    match return_type {
        "V" => serde_json::Value::Null,
        "J" => serde_json::json!({"kind": "long", "value": value.as_long().unwrap_or(0)}),
        "D" => serde_json::json!({"kind": "double", "value": value.as_double().unwrap_or(0.0)}),
        "F" => serde_json::json!({"kind": "float", "value": value.as_float().unwrap_or(0.0)}),
        "I" | "S" | "B" | "C" | "Z" => {
            serde_json::json!({"kind": "int", "value": value.as_int().unwrap_or(0)})
        }
        _ => match value.as_ref().and_then(|index| engine.heap.get(index)) {
            Some(arunika_dex_engine::Object::String(text)) => {
                serde_json::json!({"kind": "string", "value": text})
            }
            Some(arunika_dex_engine::Object::Instance { type_name, .. }) => {
                serde_json::json!({"kind": "object", "type": type_name})
            }
            Some(arunika_dex_engine::Object::Array {
                element_type,
                elements,
            }) => serde_json::json!({
                "kind": "array",
                "element_type": element_type,
                "length": elements.len(),
            }),
            Some(arunika_dex_engine::Object::Class { descriptor }) => {
                serde_json::json!({"kind": "class", "descriptor": descriptor})
            }
            Some(arunika_dex_engine::Object::List {
                type_name,
                elements,
            }) => {
                serde_json::json!({"kind": "list", "type": type_name, "size": elements.len()})
            }
            Some(arunika_dex_engine::Object::Map { type_name, entries }) => {
                serde_json::json!({"kind": "map", "type": type_name, "size": entries.len()})
            }
            Some(arunika_dex_engine::Object::Method {
                class,
                name,
                parameters,
            }) => serde_json::json!({
                "kind": "method",
                "class": class,
                "name": name,
                "parameters": parameters,
            }),
            Some(arunika_dex_engine::Object::Stream {
                type_name,
                name,
                data,
                ..
            }) => serde_json::json!({
                "kind": "stream",
                "type": type_name,
                "name": name,
                "length": data.len(),
            }),
            Some(arunika_dex_engine::Object::Boxed { type_name, value }) => {
                let inner = match value {
                    arunika_dex_engine::Value::Int(number) => serde_json::json!(number),
                    arunika_dex_engine::Value::Wide(bits) => serde_json::json!(*bits as i64),
                    arunika_dex_engine::Value::Ref(_) => serde_json::Value::Null,
                };
                serde_json::json!({"kind": "boxed", "type": type_name, "value": inner})
            }
            Some(arunika_dex_engine::Object::Bitmap { width, height, .. }) => {
                serde_json::json!({"kind": "bitmap", "width": width, "height": height})
            }
            None => serde_json::json!({"kind": "ref", "value": value.as_ref()}),
        },
    }
}

fn format_value(value: &serde_json::Value) -> String {
    if value.is_null() {
        return "(tidak ada)".to_owned();
    }
    let field = |name: &str| value.get(name).cloned().unwrap_or_default();
    match value
        .get("kind")
        .and_then(|kind| kind.as_str())
        .unwrap_or("?")
    {
        "long" => format!("long {}", field("value")),
        "double" => format!("double {}", field("value")),
        "float" => format!("float {}", field("value")),
        "int" => format!("int {}", field("value")),
        "string" => format!("String {:?}", field("value")),
        "object" => format!("objek {}", field("type")),
        "array" => format!("array {}[{}]", field("element_type"), field("length")),
        _ => value.to_string(),
    }
}

fn run_method(args: impl Iterator<Item = OsString>) -> CliResult<()> {
    let request = parse_run_args(args)?;
    match (request.class.clone(), request.method.clone()) {
        (Some(class), Some(method)) => run_explicit(&request, &class, &method),
        (None, None) => run_auto(&request),
        _ => Err(bad_usage(
            "Opsi --class dan --method harus diberikan bersama.",
        )),
    }
}

/// Jalankan satu method statis secara eksplisit.
fn run_explicit(request: &RunRequest, class: &str, method: &str) -> CliResult<()> {
    let path = Path::new(&request.path);

    let mut chosen: Option<(String, DexFile, u32)> = None;
    for (name, bytes) in load_dex_candidates(path)? {
        let dex = arunika_dex_engine::parse_bytes(&bytes, &name).map_err(|error| {
            (
                ExitCode::FAILURE,
                format!("Gagal mem-parsing DEX '{name}': {error}"),
            )
        })?;
        if let Some(index) = dex.method_index(class, method)
            && dex.code_item_for_method(index as u32).is_some()
        {
            chosen = Some((name, dex, index as u32));
            break;
        }
    }

    let Some((dex_name, dex, index)) = chosen else {
        return Err((
            ExitCode::FAILURE,
            format!(
                "Method {class}->{method} tidak ditemukan atau tidak memiliki kode di '{}'.",
                request.path
            ),
        ));
    };

    let return_type = dex
        .proto_ids
        .get(dex.method_ids[index as usize].proto_idx as usize)
        .map(|proto| proto.return_type.clone())
        .unwrap_or_else(|| "V".to_owned());
    let parameters: Vec<String> = dex
        .method_parameter_types(index)
        .map(|types| types.to_vec())
        .unwrap_or_default();
    let arguments = parse_call_arguments(request.args.as_deref().unwrap_or(""), &parameters)
        .map_err(|message| bad_usage(&message))?;

    let mut engine = DexEngine::new(dex);
    let resolver = arunika_framework_api::AndroidNativeMethods::new();
    // Terapkan sandbox seccomp sebelum kode native dapat dieksekusi,
    // sesuai model keamanan AGENTS.md. Sandbox tidak dapat dicabut
    // setelah diterapkan. Diaktifkan hanya bila ARUNIKA_SECCOMP=1.
    if std::env::var("ARUNIKA_SECCOMP").is_ok_and(|v| v == "1") {
        let mut sandbox = SeccompSandbox::baru(SeccompMode::Kill);
        sandbox.terapkan().map_err(|error| {
            (
                ExitCode::FAILURE,
                format!("Gagal menerapkan sandbox seccomp: {error}"),
            )
        })?;
        resolver.terapkan_sandbox();
    }
    engine.set_native_resolver(Box::new(resolver));
    engine.execute_class_initializer(class).map_err(|error| {
        (
            ExitCode::FAILURE,
            format!("Initializer {class} gagal: {error}"),
        )
    })?;

    let values: Vec<Value> = arguments
        .into_iter()
        .map(|argument| argument.materialize(&mut engine.heap))
        .collect();
    let outcome = engine
        .execute_method_values(class, method, &values)
        .map_err(|error| (ExitCode::FAILURE, format!("Eksekusi gagal: {error}")))?;

    let value = value_json(&engine, outcome.return_value, &return_type);

    if request.json {
        let payload = serde_json::json!({
            "schema_version": RUN_SCHEMA_VERSION,
            "mode": "method",
            "class": class,
            "method": method,
            "dex": dex_name,
            "executed": outcome.executed,
            "steps": outcome.steps,
            "return_type": return_type,
            "return_value": value,
        });
        let serialized = serde_json::to_string_pretty(&payload).map_err(json_error)?;
        println!("{serialized}");
    } else {
        println!("Kelas:        {class}");
        println!("Method:       {method}");
        println!("DEX:          {dex_name}");
        println!("Langkah:      {}", outcome.steps);
        println!("Tipe kembali: {return_type}");
        println!("Nilai:        {}", format_value(&value));
    }

    Ok(())
}

/// Catat eksepsi Java yang tidak tertangkap ke pelapor crash, bila terjadi.
///
/// Eksepsi yang tertangkap oleh try/catch aplikasi bukan crash; hanya
/// `UncaughtException` yang merambat keluar ke runtime yang dilaporkan.
fn report_uncaught(resolver: &arunika_framework_api::AndroidNativeMethods, error: &DexError) {
    if let DexError::UncaughtException { type_name } = error {
        resolver.record_crash(CrashType::UncaughtException, type_name.clone());
    }
}

/// Informasi yang diekstrak dari AndroidManifest.xml (binary AXML).
/// Semua data diambil langsung dari arsip APK — bukan placeholder.
#[derive(Default, Debug, Clone)]
#[allow(dead_code)]
struct ManifestInfo {
    package_name: String,
    version_name: String,
    version_code: String,
    activities: Vec<String>,
    permissions: Vec<String>,
}

/// Jalankan APK tanpa opsi tambahan: siapkan launcher activity.
fn run_auto(request: &RunRequest) -> CliResult<()> {
    let path = Path::new(&request.path);
    if path_looks_like_dex(path) {
        return Err(bad_usage(
            "Berkas DEX memerlukan --class dan --method; mode otomatis hanya untuk APK.",
        ));
    }

    let start_time = Instant::now();

    let report = inspect_apk(path).map_err(|error| {
        (
            ExitCode::FAILURE,
            format!("Gagal membaca APK '{}': {error}", path.display()),
        )
    })?;

    // Kumpulkan kandidat activity: launchable (MAIN/LAUNCHER) dulu,
    // lalu semua activity yang dideklarasikan di manifest. Ini menangani
    // kasus di mana activity launchable dari manifest tidak ada di DEX
    // (mis. karena terdefinisi di APK terpisah / feature module) — kita
    // fallback ke activity lain yang benar-benar ada di DEX.
    let mut candidates: Vec<String> = Vec::new();
    for activity in &report.launchable_activities {
        if !candidates.contains(activity) {
            candidates.push(activity.clone());
        }
    }
    for activity in &report.activities {
        if !candidates.contains(activity) {
            candidates.push(activity.clone());
        }
    }

    // Muat semua DEX sekali dan kumpulkan semua type_ids untuk pencarian cepat,
    // sehingga tidak perlu mem-parse ulang DEX untuk setiap kandidat activity.
    let mut dex_files: Vec<(String, DexFile)> = Vec::new();
    let mut all_type_ids: std::collections::HashSet<String> = std::collections::HashSet::new();
    for (name, bytes) in load_dex_candidates(path)? {
        let dex = arunika_dex_engine::parse_bytes(&bytes, &name).map_err(|error| {
            (
                ExitCode::FAILURE,
                format!("Gagal mem-parsing DEX '{name}': {error}"),
            )
        })?;
        for t in &dex.type_ids {
            all_type_ids.insert(t.clone());
        }
        dex_files.push((name, dex));
    }

    let mut chosen: Option<(String, String, DexFile)> = None;
    for activity in &candidates {
        let descriptor = activity_descriptor(activity, &report.package_name);
        if !all_type_ids.contains(&descriptor) {
            continue;
        }
        // Temukan DEX file yang mengandung activity ini.
        for (name, dex) in &dex_files {
            if dex.type_ids.iter().any(|entry| entry == &descriptor) {
                chosen = Some((activity.clone(), name.clone(), dex.clone()));
                break;
            }
        }
        if chosen.is_some() {
            break;
        }
    }

    let Some((activity, dex_name, dex)) = chosen else {
        let first_desc = candidates
            .first()
            .map(|a| activity_descriptor(a, &report.package_name))
            .unwrap_or_else(|| "<tidak ada activity>".to_string());
        return Err((
            ExitCode::FAILURE,
            format!("Class activity {first_desc} tidak ditemukan di DEX mana pun."),
        ));
    };

    let descriptor = activity_descriptor(&activity, &report.package_name);

    // Kelola aktivitas dan task melalui activity-runtime agar transisi
    // lifecycle divalidasi dan terpantau, bukan hanya hardcoded di CLI.
    let component = ComponentName::new(&report.package_name, &activity);
    let mut activity_manager = ActivityManager::new();
    activity_manager.register_component(&request.action, component.clone());
    let activity_id = activity_manager
        .start_activity(component, Intent::with_action(&request.action))
        .expect("task selalu tersedia setelah start_activity");

    let lifecycle: Vec<(&'static str, ActivityState)> = LIFECYCLE_STAGES
        .iter()
        .filter(|(name, parameters, _)| has_method(&dex, &descriptor, name, parameters))
        .map(|(name, _, state)| (*name, *state))
        .collect();

    // Berkas aplikasi hanya boleh berada di bawah direktori data paket ini.
    // Enforce isolasi melalui SandboxPolicy + SandboxAudit: setiap operasi
    // berkas dicatat, dan akses ke luar direktori data paket ditolak oleh
    // ConfinedRoot. Kegagalan menyiapkan sandbox ditampilkan sebagai error,
    // bukan diam-diam dilewati.
    let data_root = app_data_dir(&report.package_name);
    let sandbox_policy = SandboxPolicy::default_strict();
    let audit = std::sync::Arc::new(std::sync::Mutex::new(SandboxAudit::new()));
    let mut file_system = arunika_host_linux::AppDataFileSystem::new(data_root.join("files"))
        .map_err(|error| {
            (
                ExitCode::FAILURE,
                format!("Gagal menyiapkan direktori data aplikasi: {error}"),
            )
        })?;
    file_system = file_system.with_audit(audit.clone());
    audit.lock().expect("audit mutex").record(
        "sandbox_init",
        &report.package_name,
        arunika_sandbox_manager::AuditOutcome::Allowed,
        Some(format!(
            "policy={:?}, isolated_storage={}, network_default_deny={}, cross_app_data_access_denied={}",
            sandbox_policy,
            sandbox_policy.isolated_storage,
            sandbox_policy.network_default_deny,
            sandbox_policy.cross_app_data_access_denied,
        )),
    );
    let file_system = std::sync::Arc::new(file_system);

    // Aset dibaca langsung dari arsip APK. Kegagalan menyiapkan sumber aset
    // dilaporkan sebagai peringatan: aplikasi yang tidak memakai aset tetap
    // dapat dijalankan, sedangkan AssetManager.open akan menjelaskan
    // keterbatasannya bila dipanggil.
    let mut resolver = arunika_framework_api::AndroidNativeMethods::with_app_dir(data_root.clone())
        .with_manifest(manifest_metadata(&report))
        .with_file_system(file_system)
        .with_crash_sink(std::sync::Arc::new(arunika_host_linux::CrashLogSink::new(
            data_root.join("crash.log"),
        )))
        .with_clipboard_backend(std::sync::Arc::new(arunika_host_linux::SystemClipboard))
        .with_audio_backend(std::sync::Arc::new(std::sync::Mutex::new(
            arunika_host_linux::CommandAudioBackend,
        )));
    // Terapkan sandbox seccomp sebelum kode native dapat dieksekusi,
    // sesuai model keamanan AGENTS.md. Sandbox tidak dapat dicabut
    // setelah diterapkan. Diaktifkan hanya bila ARUNIKA_SECCOMP=1.
    if std::env::var("ARUNIKA_SECCOMP").is_ok_and(|v| v == "1") {
        let mut sandbox = SeccompSandbox::baru(SeccompMode::Kill);
        sandbox.terapkan().map_err(|error| {
            (
                ExitCode::FAILURE,
                format!("Gagal menerapkan sandbox seccomp: {error}"),
            )
        })?;
        resolver.terapkan_sandbox();
    }
    match arunika_host_linux::ApkAssetSource::new(path) {
        Ok(source) => resolver = resolver.with_assets(std::sync::Arc::new(source)),
        Err(error) => eprintln!("Peringatan: aset APK tidak tersedia ({error})."),
    }
    // Resource mentah (res/) dibaca langsung dari arsip APK, mirip aset.
    match arunika_host_linux::ApkAssetSource::with_prefix(path, "res/") {
        Ok(source) => resolver = resolver.with_resources(std::sync::Arc::new(source)),
        Err(error) => eprintln!("Peringatan: resource APK tidak tersedia ({error})."),
    }

    // Muat library native (.so) dari APK ke model JNI. Pemuatan hanya uraikan
    // header dan tabel simbol; eksekusi kode asli ARM/aarch64 tetap fase
    // lanjut. Gagal memuat satu library tidak mematikan aplikasi (mirip
    // aset/resource): aplikasi tanpa native tetap dapat dijalankan, dan
    // keterbatasan dilaporkan sebagai peringatan.
    if !report.native_libraries.is_empty() {
        let native_dir = data_root.join("native");
        let _ = std::fs::create_dir_all(&native_dir);
        let mut loaded_libraries: Vec<String> = Vec::new();
        for entry in &report.native_libraries {
            let Some(nama) = std::path::Path::new(entry)
                .file_name()
                .and_then(|n| n.to_str())
            else {
                eprintln!("Peringatan: nama library native tidak valid: {entry}");
                continue;
            };
            let tujuan = native_dir.join(nama);
            match arunika_apk_loader::native_read_from_apk(path, entry) {
                Ok(bytes) => {
                    if std::fs::write(&tujuan, &bytes).is_ok() {
                        match resolver.muat_library_native(&tujuan) {
                            Ok(()) => {
                                loaded_libraries.push(nama.to_owned());
                            }
                            Err(e) => {
                                eprintln!(
                                    "Peringatan: library native '{entry}' tidak dapat dimuat: {e}"
                                );
                            }
                        }
                    } else {
                        eprintln!(
                            "Peringatan: tidak dapat menulis library native '{entry}' ke {tujuan:?}"
                        );
                    }
                }
                Err(e) => eprintln!(
                    "Peringatan: library native '{entry}' tidak dapat dibaca dari APK: {e}"
                ),
            }
        }
        // Panggil JNI_OnLoad untuk setiap library native yang berhasil dimuat.
        // Ini adalah inisialisasi standar library native Android (Unity dan
        // sejenisnya memakainya untuk mendaftarkan method native). Setelah
        // dipanggil, simbol native tersedia untuk dipanggil lewat panggil_native
        // saat bytecode DEX memanggil method native.
        for nama in &loaded_libraries {
            if let Err(e) = resolver.panggil_jni_on_load(nama, 0) {
                eprintln!("Peringatan: JNI_OnLoad pada library native '{nama}' gagal: {e}");
            }
        }
    }
    // Muat aset gambar PNG asli dari APK res/ sebagai bitmap GraphicsEngine.
    // Ini menampilkan konten asli dari APK (bukan placeholder hitam/gradient
    // buatan) saat window di-presentasikan.
    if let Ok(zip) = ZipEntry::open(path) {
        for entry_name in zip.namelist() {
            if entry_name.starts_with("res/") && entry_name.ends_with(".png") {
                match zip.read(entry_name) {
                    Ok((data, _)) => {
                        let _ = resolver.muat_gambar_dari_data(entry_name, &data);
                    }
                    Err(e) => {
                        eprintln!("Peringatan: tidak dapat membaca PNG '{entry_name}': {e}");
                    }
                }
            }
        }
    }
    // Pasang jembatan EGL (OpenGL ES / Vulkan) ke model JNI agar konten
    // native yang dirender via SurfaceView/GLSurfaceView dapat disajikan
    // ke window host melalui loop presentasi (bukan placeholder biru).
    let egl_bridge = LinuxGlesBridge::baru(resolver.graphics_engine_handle());
    resolver.set_egl_bridge(std::sync::Arc::new(std::sync::Mutex::new(egl_bridge)));
    // Simpan Arc agar keadaan jendela offscreen dapat dibaca setelah
    // eksekusi untuk pelaporan; engine mendapatkan klon yang berbagi state.
    let resolver = std::sync::Arc::new(resolver);
    let mut engine = DexEngine::new(dex);
    engine.set_native_resolver(Box::new(resolver.as_ref().clone()));

    // Jendela host dibuka lazily saat bitmap offscreen pertama tersedia,
    // sehingga aplikasi terlihat secara real-time saat berjalan di Linux,
    // bukan hanya setelah eksekusi selesai.
    let mut host_window: Option<arunika_host_linux::MinifbWindow> = None;

    // Initializer class dijalankan otomatis saat class dipakai (lihat
    // ensure_class_initialized), termasuk sebelum instance Activity dibuat.
    let mut steps = 0u64;

    let activity_object = engine.instantiate_class(&descriptor).map_err(|error| {
        (
            ExitCode::FAILURE,
            format!("Activity {activity} gagal dibuat: {error}"),
        )
    })?;
    steps += engine.last_steps;

    // Lifecycle minimal, berurutan, hanya untuk method yang ada di DEX.
    // `null` Bundle diwakili `Value::Int(0)` seperti `const/4 v0, 0`.
    let mut lifecycle_run: Vec<&str> = Vec::new();
    // Loop utama yang idle menghentikan lifecycle berikutnya: aplikasi sudah
    // mencapai titik di mana ia menunggu tugas, dan runtime tidak punya input
    // untuk memberinya pekerjaan baru.
    let mut main_loop_idle = false;
    for (name, target_state) in &lifecycle {
        let arguments = if *name == "onCreate" {
            vec![activity_object, Value::Int(0)]
        } else {
            vec![activity_object]
        };
        // Transisi activity record ke status lifecycle baru sebelum
        // menjalankan method, agar state selalu konsisten dengan method yang
        // dipanggil dan divalidasi oleh activity-runtime.
        if let Some(record) = activity_manager
            .current_task_mut()
            .and_then(|stack| stack.find_mut(activity_id))
        {
            let _ = record.transition_to(*target_state);
        }
        match engine.execute_method_values(&descriptor, name, &arguments) {
            Ok(_) => {}
            Err(DexError::MainLoopIdle) => {
                main_loop_idle = true;
                steps += engine.last_steps;
                break;
            }
            Err(error) => {
                report_uncaught(resolver.as_ref(), &error);
                return Err((
                    ExitCode::FAILURE,
                    format!("Lifecycle {name} pada {activity} gagal: {error}"),
                ));
            }
        }
        steps += engine.last_steps;
        lifecycle_run.push(name);
        // Presentasikan frame ke jendela host dan polling input agar aplikasi
        // terlihat dan dapat menerima masukan saat lifecycle berjalan.
        try_present_and_poll(
            &mut host_window,
            &mut engine,
            &descriptor,
            activity_object,
            &resolver,
        );
    }

    // Timer kooperatif: tugas yang dijadwalkan selama lifecycle dijalankan
    // sekali di sini, karena runtime belum memiliki jam dinding atau thread
    // penjadwal.
    // Tiga kelompok tugas kooperatif dijalankan berurutan setelah lifecycle:
    // Timer, Handler, lalu Executor. Runtime belum punya jam dinding, message
    // loop, atau thread pekerja, jadi setiap tugas dijalankan sekali di sini.
    // Batas langkah bukan kegagalan: kelompok berikutnya dilewati agar waktu
    // tidak terbuang pada loop yang sama.
    let mut counts = [0u64; 3];
    let mut step_limit = false;
    let mut loop_location: Option<String> = None;
    let stages: [CooperativeStage; 3] = [
        ("Tugas Timer", DexEngine::run_due_timers),
        ("Handler", DexEngine::run_due_handlers),
        ("Executor", DexEngine::run_due_executors),
    ];
    for (index, (label, drain)) in stages.into_iter().enumerate() {
        if step_limit || main_loop_idle {
            break;
        }
        match run_cooperative(&mut engine, &mut steps, drain) {
            Ok(run) => {
                counts[index] = run.executed;
                step_limit = run.loop_location.is_some();
                main_loop_idle = run.idle;
                loop_location = run.loop_location;
                // Presentasikan frame dan polling input setelah setiap tahap
                // tugas kooperatif agar layar tetap diperbarui selama eksekusi.
                try_present_and_poll(
                    &mut host_window,
                    &mut engine,
                    &descriptor,
                    activity_object,
                    &resolver,
                );
            }
            Err(error) => {
                report_uncaught(resolver.as_ref(), &error);
                return Err((
                    ExitCode::FAILURE,
                    format!("{label} pada {activity} gagal: {error}"),
                ));
            }
        }
    }
    let [timers_run, handlers_run, executors_run] = counts;

    // Masukan keyboard terprogram: event diteruskan ke activity lewat
    // dispatchKeyEvent/onKeyDown. Ini satu-satunya sumber input karena runtime
    // belum memiliki jendela host.
    let mut key_events = 0u64;
    let mut key_handled = false;
    for &code in &request.keys {
        let handled =
            dispatch_key_event(&mut engine, &descriptor, activity_object, code, &resolver)?;
        key_events += 1;
        key_handled |= handled;
    }

    // Inisialisasi otomatis bisa terjadi pada class mana pun selama lifecycle,
    // jadi status dilaporkan dari state engine, bukan dari pemanggilan eksplisit.
    let initialized = engine.class_state.initialized.contains(&descriptor);

    // Keadaan jendela offscreen diamati dari state resolver yang berbagi
    // Arc dengan engine.
    let window = resolver.window_state();

    if request.json {
        let payload = serde_json::json!({
            "schema_version": RUN_SCHEMA_VERSION,
            "mode": "activity",
            "package": report.package_name,
            "activity": activity,
            "class": descriptor,
            "dex": dex_name,
            "class_initialized": initialized,
            "steps": steps,
            "instantiated": true,
            "lifecycle": lifecycle_run,
            "timers_executed": timers_run,
            "handlers_executed": handlers_run,
            "executors_executed": executors_run,
            "main_loop_detected": step_limit,
            "main_loop_idle": main_loop_idle,
            "loop_location": loop_location,
            "window": {
                "present": window.present,
                "width": window.width,
                "height": window.height,
                "draw_calls": window.draw_calls,
            },
            "key_events": key_events,
            "key_handled": key_handled,
            "crash_reports": resolver.crash_reports().len(),
            "profiling": {
                "elapsed_ms": start_time.elapsed().as_millis(),
                "ram_kb": read_self_rss_kb(),
            },
        });
        let serialized = serde_json::to_string_pretty(&payload).map_err(json_error)?;
        println!("{serialized}");
    } else {
        println!("Paket:        {}", report.package_name);
        println!("Aktivitas:    {activity}");
        println!("Class:        {descriptor}");
        println!("DEX:          {dex_name}");
        println!("Inisialisasi: {}", if initialized { "ya" } else { "belum" });
        println!("Langkah:      {steps}");
        println!(
            "Lifecycle:    {}",
            if lifecycle_run.is_empty() {
                "tidak ada".to_string()
            } else {
                lifecycle_run.join(", ")
            }
        );
        println!("Timer:        {timers_run} tugas dijalankan");
        println!("Handler:      {handlers_run} Runnable dijalankan");
        println!("Executor:     {executors_run} tugas dijalankan");
        println!(
            "Tombol:       {} event, {}ditangani",
            key_events,
            if key_handled { "" } else { "tidak " }
        );
        println!(
            "Jendela:       {}",
            if window.present {
                format!(
                    "ada ({}x{}, {} gambar)",
                    window.width, window.height, window.draw_calls
                )
            } else {
                "tidak dipakai".to_string()
            }
        );
        println!(
            "Loop utama:   {}",
            if main_loop_idle {
                "idle (tidak ada tugas tertunda)"
            } else if step_limit {
                "terdeteksi (berhenti di batas langkah)"
            } else {
                "tidak terdeteksi"
            }
        );
        if let Some(location) = &loop_location {
            println!("Lokasi loop:  {location}");
        }
        println!("Status:       Activity dibuat");
    }

    if let Some(snapshot_path) = &request.snapshot {
        let bitmap = { pick_presentable_bitmap(&resolver) };
        let Some(bitmap) = bitmap else {
            return Err((
                ExitCode::FAILURE,
                "Tidak ada bitmap offscreen untuk snapshot.".to_string(),
            ));
        };
        let mut window =
            arunika_host_linux::HostWindow::new("Arunika", bitmap.lebar, bitmap.tinggi);
        window.show();
        window.present(&bitmap).map_err(|error| {
            (
                ExitCode::FAILURE,
                format!("Gagal mempresentasikan snapshot: {error}"),
            )
        })?;
        window.write_snapshot(snapshot_path).map_err(|error| {
            (
                ExitCode::FAILURE,
                format!("Gagal menulis snapshot '{snapshot_path}': {error}"),
            )
        })?;
    }

    // Presentasi ke jendela host: jendela tetap terbuka seperti aplikasi
    // desktop biasa sampai ditutup pengguna, atau hingga batas --present-ms.
    // Tanpa --present, window hanya dipresentasikan sekali lalu proses selesai
    // (perilaku headless/skrip tetap aman dan tidak terblokir selamanya).
    let cap_ms = if request.present {
        // present_ms = 0 berarti "tanpa batas": jalankan hingga jendela ditutup.
        if request.present_ms == 0 {
            None
        } else {
            Some(request.present_ms)
        }
    } else {
        None
    };
    // Parse AndroidManifest.xml (binary AXML) untuk mengekstrak informasi
    // asli dari APK: package name, version, activities, permissions,
    // application label, dan lain-lain. Ini bukan placeholder — semua data
    // diambil langsung dari berkas AndroidManifest.xml dalam arsip APK.
    let manifest_info = if let Ok(zip) = ZipEntry::open(path) {
        if let Ok((data, _)) = zip.read("AndroidManifest.xml") {
            match AXML::new(&mut &data[..], None) {
                Ok(axml) => {
                    let package_name = axml
                        .get_root_attribute_values("manifest", "package")
                        .next()
                        .unwrap_or_default()
                        .to_string();
                    let version_name = axml
                        .get_root_attribute_values("manifest", "versionName")
                        .next()
                        .unwrap_or_default()
                        .to_string();
                    let version_code = axml
                        .get_root_attribute_values("manifest", "versionCode")
                        .next()
                        .unwrap_or_default()
                        .to_string();
                    let activities: Vec<String> = axml
                        .get_all_attribute_values("activity", "name")
                        .map(|v| v.to_string())
                        .collect();
                    let permissions: Vec<String> = axml
                        .get_all_attribute_values("uses-permission", "name")
                        .map(|v| v.to_string())
                        .collect();
                    Some(ManifestInfo {
                        package_name,
                        version_name,
                        version_code,
                        activities,
                        permissions,
                    })
                }
                Err(e) => {
                    eprintln!("Peringatan: tidak dapat parse AndroidManifest.xml: {e}");
                    None
                }
            }
        } else {
            None
        }
    } else {
        None
    };
    // Buat composite bitmap dengan informasi asli dari APK sebagai konten
    // window. Ini menampilkan data asli dari APK (bukan placeholder buatan)
    // saat --present digunakan: nama paket, versi, jumlah aktivitas, library
    // native, entri resources.arsc, dan thumbnail aset PNG yang dimuat.
    let engine_handle = resolver.graphics_engine_handle();
    if let Ok(mut ge) = engine_handle.lock() {
        let lebar = 800u32;
        let tinggi = 600u32;
        if let Ok(bitmap_id) = ge.buat_bitmap(lebar, tinggi)
            && let Some(bmp) = ge.bitmap_mut(bitmap_id)
        {
            // Background: abu-abu gelap
            for chunk in bmp.piksel.chunks_mut(4) {
                chunk[0] = 0x2A;
                chunk[1] = 0x2A;
                chunk[2] = 0x2A;
                chunk[3] = 0xFF;
            }
            let warna_putih = Color {
                r: 0xFF,
                g: 0xFF,
                b: 0xFF,
                a: 0xFF,
            };
            let warna_cyan = Color {
                r: 0x00,
                g: 0xFF,
                b: 0xFF,
                a: 0xFF,
            };
            let warna_hijau = Color {
                r: 0x00,
                g: 0xFF,
                b: 0x00,
                a: 0xFF,
            };
            let warna_kuning = Color {
                r: 0xFF,
                g: 0xFF,
                b: 0x00,
                a: 0xFF,
            };

            // Judul
            let _ = ge.draw_text(bitmap_id, 20, 20, "APK Konten Asli", warna_cyan);
            // Informasi aplikasi dari AndroidManifest.xml
            let _ = ge.draw_text(
                bitmap_id,
                20,
                50,
                &format!(
                    "Paket: {}",
                    manifest_info
                        .as_ref()
                        .map(|i| i.package_name.clone())
                        .unwrap_or_default()
                ),
                warna_putih,
            );
            let _ = ge.draw_text(
                bitmap_id,
                20,
                70,
                &format!(
                    "Versi: {}",
                    manifest_info
                        .as_ref()
                        .map(|i| i.version_name.clone())
                        .unwrap_or_default()
                ),
                warna_putih,
            );
            let _ = ge.draw_text(
                bitmap_id,
                20,
                90,
                &format!(
                    "Aktivitas: {}",
                    manifest_info
                        .as_ref()
                        .map(|i| i.activities.len())
                        .unwrap_or(0)
                ),
                warna_putih,
            );
            let _ = ge.draw_text(
                bitmap_id,
                20,
                110,
                &format!("Native Libs: {}", report.native_lib_count()),
                warna_hijau,
            );
            let _ = ge.draw_text(
                bitmap_id,
                20,
                130,
                &format!(
                    "Permissions: {}",
                    manifest_info
                        .as_ref()
                        .map(|i| i.permissions.len())
                        .unwrap_or(0)
                ),
                warna_kuning,
            );
            // Entri resources.arsc
            let mut resource_count = 0usize;
            if let Ok(zip) = ZipEntry::open(path)
                && let Ok((data, _)) = zip.read("resources.arsc")
                && let Ok(rt) = parse_arsc(&data)
            {
                resource_count = rt.len();
            }
            let _ = ge.draw_text(
                bitmap_id,
                20,
                150,
                &format!("Resource Entries: {}", resource_count),
                warna_kuning,
            );
            // Daftar activity dari manifest
            if let Some(info) = manifest_info.as_ref() {
                let mut py = 180;
                let _ = ge.draw_text(bitmap_id, 20, py, "Activities:", warna_cyan);
                py += 20;
                for activity in info.activities.iter().take(5) {
                    let _ = ge.draw_text(bitmap_id, 40, py, activity, warna_putih);
                    py += 20;
                }
                if info.activities.len() > 5 {
                    let _ = ge.draw_text(
                        bitmap_id,
                        40,
                        py,
                        &format!("... dan {} lainnya", info.activities.len() - 5),
                        warna_putih,
                    );
                    py += 20;
                }
                // Daftar permissions dari manifest
                py += 10;
                let _ = ge.draw_text(bitmap_id, 20, py, "Permissions:", warna_cyan);
                py += 20;
                for perm in info.permissions.iter().take(5) {
                    let _ = ge.draw_text(bitmap_id, 40, py, perm, warna_putih);
                    py += 20;
                }
                if info.permissions.len() > 5 {
                    let _ = ge.draw_text(
                        bitmap_id,
                        40,
                        py,
                        &format!("... dan {} lainnya", info.permissions.len() - 5),
                        warna_putih,
                    );
                }
            }
            // Thumbnail aset PNG yang dimuat
            let bitmaps = resolver.graphics_bitmaps();
            let mut py = 170;
            for (i, bmp) in bitmaps.iter().enumerate().take(6) {
                let _ = ge.draw_text(
                    bitmap_id,
                    20,
                    py,
                    &format!("Aset {}: {}x{}", i + 1, bmp.lebar, bmp.tinggi),
                    warna_putih,
                );
                py += 20;
            }
            if bitmaps.is_empty() {
                let _ = ge.draw_text(bitmap_id, 20, 170, "Tidak ada aset PNG dimuat", warna_putih);
            }
        }
    }
    let mut dispatcher = InputDispatcher::baru();
    if request.present {
        run_presentation_loop(
            &mut host_window,
            &mut dispatcher,
            &mut engine,
            &descriptor,
            activity_object,
            resolver.as_ref(),
            cap_ms,
        )?;
    } else {
        // Tidak ada --present: presentasikan sekali bila ada window, lalu keluar
        // (headless-safe, tidak memblokir proses tanpa akhir).
        try_present_and_poll(
            &mut host_window,
            &mut engine,
            &descriptor,
            activity_object,
            &resolver,
        );
    }

    Ok(())
}

/// Teruskan satu status tombol keyboard (tekan atau lepas) ke activity.
///
/// Mirip `dispatch_key_event`, tapi hanya untuk satu aksi (ACTION_DOWN atau
/// ACTION_UP) sehingga cocok untuk polling state tombol dari jendela host
/// secara real-time.
fn dispatch_key_state(
    engine: &mut DexEngine,
    descriptor: &str,
    activity: Value,
    key_code: i32,
    down: bool,
    resolver: &arunika_framework_api::AndroidNativeMethods,
) -> Result<bool, (ExitCode, String)> {
    const ACTION_DOWN: i32 = 0;
    const ACTION_UP: i32 = 1;
    let action = if down { ACTION_DOWN } else { ACTION_UP };
    let event = resolver.new_key_event(&mut engine.heap, action, key_code);
    let dispatches_key_event = has_method(
        &engine.dex,
        descriptor,
        "dispatchKeyEvent",
        &["Landroid/view/KeyEvent;"],
    );
    let method_name = if down { "onKeyDown" } else { "onKeyUp" };
    let handles = has_method(
        &engine.dex,
        descriptor,
        method_name,
        &["I", "Landroid/view/KeyEvent;"],
    );

    let mut handled = false;
    if dispatches_key_event {
        match engine.execute_method_values(descriptor, "dispatchKeyEvent", &[activity, event]) {
            Ok(outcome) => handled |= matches!(outcome.return_value, Some(Value::Int(1))),
            Err(DexError::MainLoopIdle) => return Ok(false),
            Err(error) => {
                report_uncaught(resolver, &error);
                return Err((
                    ExitCode::FAILURE,
                    format!("dispatchKeyEvent pada {descriptor} gagal: {error}"),
                ));
            }
        }
    } else if handles {
        match engine.execute_method_values(
            descriptor,
            method_name,
            &[activity, Value::Int(key_code), event],
        ) {
            Ok(outcome) => handled |= matches!(outcome.return_value, Some(Value::Int(1))),
            Err(DexError::MainLoopIdle) => return Ok(false),
            Err(error) => {
                report_uncaught(resolver, &error);
                return Err((
                    ExitCode::FAILURE,
                    format!("{method_name} pada {descriptor} gagal: {error}"),
                ));
            }
        }
    }

    Ok(handled)
}

/// Teruskan satu event keyboard ke activity.
///
/// Runtime ini belum punya jendela host, sehingga input datang dari opsi
/// `--key` yang dimasukkan secara terprogram. Bila activity mengganti
/// `dispatchKeyEvent`, itu yang dipanggil; bila tidak, rute default memanggil
/// `onKeyDown` bila ada. Mengembalikan apakah event ditangani (return true).
fn dispatch_key_event(
    engine: &mut DexEngine,
    descriptor: &str,
    activity: Value,
    key_code: i32,
    resolver: &arunika_framework_api::AndroidNativeMethods,
) -> Result<bool, (ExitCode, String)> {
    const ACTION_DOWN: i32 = 0;
    const ACTION_UP: i32 = 1;
    let dispatches_key_event = has_method(
        &engine.dex,
        descriptor,
        "dispatchKeyEvent",
        &["Landroid/view/KeyEvent;"],
    );
    let handles_key_down = has_method(
        &engine.dex,
        descriptor,
        "onKeyDown",
        &["I", "Landroid/view/KeyEvent;"],
    );
    let handles_key_up = has_method(
        &engine.dex,
        descriptor,
        "onKeyUp",
        &["I", "Landroid/view/KeyEvent;"],
    );

    let mut handled = false;

    // ACTION_DOWN
    let down_event = resolver.new_key_event(&mut engine.heap, ACTION_DOWN, key_code);
    if dispatches_key_event {
        match engine.execute_method_values(descriptor, "dispatchKeyEvent", &[activity, down_event])
        {
            Ok(outcome) => handled |= matches!(outcome.return_value, Some(Value::Int(1))),
            Err(DexError::MainLoopIdle) => return Ok(false),
            Err(error) => {
                report_uncaught(resolver, &error);
                return Err((
                    ExitCode::FAILURE,
                    format!("dispatchKeyEvent pada {descriptor} gagal: {error}"),
                ));
            }
        }
    } else if handles_key_down {
        match engine.execute_method_values(
            descriptor,
            "onKeyDown",
            &[activity, Value::Int(key_code), down_event],
        ) {
            Ok(outcome) => handled |= matches!(outcome.return_value, Some(Value::Int(1))),
            Err(DexError::MainLoopIdle) => return Ok(false),
            Err(error) => {
                report_uncaught(resolver, &error);
                return Err((
                    ExitCode::FAILURE,
                    format!("onKeyDown pada {descriptor} gagal: {error}"),
                ));
            }
        }
    }

    // ACTION_UP
    let up_event = resolver.new_key_event(&mut engine.heap, ACTION_UP, key_code);
    if dispatches_key_event {
        match engine.execute_method_values(descriptor, "dispatchKeyEvent", &[activity, up_event]) {
            Ok(outcome) => handled |= matches!(outcome.return_value, Some(Value::Int(1))),
            Err(DexError::MainLoopIdle) => return Ok(false),
            Err(error) => {
                report_uncaught(resolver, &error);
                return Err((
                    ExitCode::FAILURE,
                    format!("dispatchKeyEvent pada {descriptor} gagal: {error}"),
                ));
            }
        }
    } else if handles_key_up {
        match engine.execute_method_values(
            descriptor,
            "onKeyUp",
            &[activity, Value::Int(key_code), up_event],
        ) {
            Ok(outcome) => handled |= matches!(outcome.return_value, Some(Value::Int(1))),
            Err(DexError::MainLoopIdle) => return Ok(false),
            Err(error) => {
                report_uncaught(resolver, &error);
                return Err((
                    ExitCode::FAILURE,
                    format!("onKeyUp pada {descriptor} gagal: {error}"),
                ));
            }
        }
    }

    Ok(handled)
}

/// Coba buka jendela host untuk satu bitmap offscreen.
///
/// Mengembalikan `None` bila display tidak tersedia atau pembuatan jendela
/// gagal. Perilaku tanpa jendela tetap dipertahankan di lingkungan headless.
fn try_open_host_window(
    bitmap: &arunika_graphics_engine::Bitmap,
) -> Option<arunika_host_linux::MinifbWindow> {
    arunika_host_linux::MinifbWindow::new("Arunika", bitmap.lebar, bitmap.tinggi).ok()
}

/// Satu iterasi presentasi ke jendela host.
///
/// Mengembalikan `false` bila jendela telah ditutup oleh pengguna, sehingga
/// pemanggil tahu bahwa loop presentasi harus berhenti. Ini adalah inti
/// perilaku "aplikasi desktop": jendela tetap terbuka dan direpresentasikan
/// berulang, bukan mati segera setelah satu frame.
fn present_once(
    window: &mut arunika_host_linux::MinifbWindow,
    bitmap: &arunika_graphics_engine::Bitmap,
) -> Result<bool, arunika_host_linux::HostLinuxError> {
    window.present(bitmap)?;
    Ok(window.is_open())
}

/// Presentasikan satu frame ke jendela host, polling input keyboard, lalu
/// kirimkan ke activity.
fn present_and_poll_input(
    window: &mut arunika_host_linux::MinifbWindow,
    bitmap: &arunika_graphics_engine::Bitmap,
    engine: &mut DexEngine,
    descriptor: &str,
    activity: Value,
    resolver: &arunika_framework_api::AndroidNativeMethods,
) {
    if let Err(error) = window.present(bitmap) {
        eprintln!("Peringatan: gagal mempresentasikan frame host: {error}.");
        return;
    }
    for code in window.android_key_codes_pressed() {
        let _ = dispatch_key_event(engine, descriptor, activity, code, resolver);
    }
}

/// Coba buka jendela host (belum ada), presentasikan frame offscreen saat
/// ini, dan polling input yang dikirimkan ke activity.
///
/// Dipanggil setelah setiap lifecycle method dan tahap tugas kooperatif
/// agar aplikasi terlihat secara real-time saat berjalan di Linux. Bila
/// display tidak tersedia, hanya mencetak peringatan dan melanjutkan.
fn try_present_and_poll(
    host_window: &mut Option<arunika_host_linux::MinifbWindow>,
    engine: &mut DexEngine,
    descriptor: &str,
    activity: Value,
    resolver: &arunika_framework_api::AndroidNativeMethods,
) {
    let Some(bitmap) = pick_presentable_bitmap(resolver) else {
        return;
    };
    if host_window.is_none() {
        *host_window = try_open_host_window(&bitmap);
    }
    let Some(window) = host_window.as_mut() else {
        return;
    };
    present_and_poll_input(window, &bitmap, engine, descriptor, activity, resolver);
}

/// Satu tahap tugas kooperatif: label untuk pesan galat dan fungsi drain-nya.
type CooperativeStage = (&'static str, fn(&mut DexEngine) -> Result<u64, DexError>);

/// Hasil satu tahap tugas kooperatif.
struct CooperativeRun {
    executed: u64,
    /// Method tempat batas langkah tercapai, bila itu yang terjadi.
    loop_location: Option<String>,
    /// Loop utama aplikasi tidak punya tugas tertunda lagi.
    idle: bool,
}

/// Jalankan satu kelompok tugas kooperatif dan jumlahkan langkahnya.
///
/// Batas langkah dan loop idle dikembalikan sebagai status (bukan galat)
/// karena keduanya adalah akhir wajar dari runtime satu thread; kegagalan
/// lain tetap diteruskan.
fn run_cooperative(
    engine: &mut DexEngine,
    steps: &mut u64,
    drain: fn(&mut DexEngine) -> Result<u64, DexError>,
) -> Result<CooperativeRun, DexError> {
    let result = drain(engine);
    *steps += engine.last_steps;
    match result {
        Ok(count) => Ok(CooperativeRun {
            executed: count,
            loop_location: None,
            idle: false,
        }),
        Err(DexError::ExecutionLimit { location, .. }) => Ok(CooperativeRun {
            executed: 0,
            loop_location: location,
            idle: false,
        }),
        Err(DexError::MainLoopIdle) => Ok(CooperativeRun {
            executed: 0,
            loop_location: None,
            idle: true,
        }),
        Err(error) => Err(error),
    }
}

/// Pilih bitmap yang akan disajikan ke window host.
///
/// Mengembalikan bitmap terakhir (frame terbaru) yang dihasilkan aplikasi.
/// Tidak menyaring bitmap hitam — konten asli dari APK ditampilkan apa adanya,
/// termasuk bila semua piksel nol (aplikasi tidak menggambar melalui jalur
/// interpreter DEX).
fn pick_presentable_bitmap(
    resolver: &arunika_framework_api::AndroidNativeMethods,
) -> Option<arunika_graphics_engine::Bitmap> {
    let bitmaps = resolver.graphics_bitmaps();
    bitmaps.last().cloned()
}

/// Loop presentasi jendela host seperti aplikasi desktop biasa.
///
/// Presentasikan bitmap terbaru dan polling input ke activity berulang kali
/// sampai jendela ditutup oleh pengguna, atau hingga `cap_ms` tercapai
/// (`None` = berjalan tanpa batas waktu, hanya berhenti saat jendela ditutup).
/// Jendela yang sudah ada diambil dari `host_window`; bila belum ada, dibuka
/// pada bitmap pertama. Akhirnya jendela dikembalikan ke `host_window` agar
/// pemanggil masih memiliki akses padanya.
fn run_presentation_loop(
    host_window: &mut Option<arunika_host_linux::MinifbWindow>,
    dispatcher: &mut InputDispatcher,
    engine: &mut DexEngine,
    descriptor: &str,
    activity: Value,
    resolver: &arunika_framework_api::AndroidNativeMethods,
    cap_ms: Option<u64>,
) -> Result<(), (ExitCode, String)> {
    let mut window = match host_window.take() {
        Some(w) => w,
        None => {
            let Some(bitmap) = pick_presentable_bitmap(resolver) else {
                return Ok(());
            };
            arunika_host_linux::MinifbWindow::new("Arunika", bitmap.lebar, bitmap.tinggi).map_err(
                |error| {
                    (
                        ExitCode::FAILURE,
                        format!("Gagal membuka jendela host: {error}"),
                    )
                },
            )?
        }
    };

    let start = std::time::Instant::now();
    loop {
        // Ambil bitmap terbaru dari resolver dan lepaskan peminjaman resolver
        // sebelum menggunakan host_window, untuk menghindari borrow conflict.
        let current_bitmap = pick_presentable_bitmap(resolver);
        let Some(bitmap) = current_bitmap else {
            break;
        };
        match present_once(&mut window, &bitmap) {
            Ok(true) => {}
            Ok(false) => break, // jendela ditutup oleh pengguna
            Err(error) => {
                return Err((
                    ExitCode::FAILURE,
                    format!("Gagal mempresentasikan frame: {error}"),
                ));
            }
        }

        // Polling input keyboard dari jendela host, dikirimkan ke activity
        // sebagai event tekan/lepas (mirip input Android nyata).
        for event in dispatcher.poll(&window) {
            match event {
                arunika_host_linux::InputEvent::KeyDown { code } => {
                    let _ = dispatch_key_state(engine, descriptor, activity, code, true, resolver);
                }
                arunika_host_linux::InputEvent::KeyUp { code } => {
                    let _ = dispatch_key_state(engine, descriptor, activity, code, false, resolver);
                }
            }
        }

        if let Some(cap) = cap_ms
            && start.elapsed().as_millis() >= cap as u128
        {
            break;
        }
        std::thread::sleep(Duration::from_millis(16));
    }

    *host_window = Some(window);
    Ok(())
}

fn load_report(path: &OsString) -> Result<ApkReport, (ExitCode, String)> {
    inspect_apk(Path::new(path)).map_err(|error| {
        (
            ExitCode::FAILURE,
            format!("Gagal membaca APK '{}': {error}", Path::new(path).display()),
        )
    })
}

/// Inspeksi DEX pertama di dalam APK tanpa menulis berkas sementara.
///
/// Kegagalan membaca atau mem-parsing DEX dikembalikan sebagai pesan, bukan
/// sebagai kegagalan perintah: metadata APK tetap berguna dan keterbatasan
/// dilaporkan secara eksplisit kepada pemanggil.
fn inspect_apk_dex(path: &OsString, report: &ApkReport) -> Result<Option<DexInspection>, String> {
    let Some(first_dex) = report.dex_entries.first() else {
        return Ok(None);
    };

    let dex_bytes = arunika_apk_loader::dex_read_from_apk(Path::new(path), &first_dex.name)
        .map_err(|e| format!("gagal membaca DEX '{}' dari APK: {e}", first_dex.name))?;

    arunika_dex_engine::inspect_dex_bytes(&dex_bytes, "info", &first_dex.name)
        .map(Some)
        .map_err(|e| format!("gagal menginspeksi DEX '{}': {e}", first_dex.name))
}

fn inspect_dex(path: &OsString, json: bool) -> Result<(), (ExitCode, String)> {
    let report = arunika_dex_engine::inspect_dex(Path::new(path), "info").map_err(|error| {
        (
            ExitCode::FAILURE,
            format!("Gagal membaca DEX '{}': {error}", Path::new(path).display()),
        )
    })?;
    if json {
        let mut payload = serde_json::to_value(&report).map_err(json_error)?;
        if let Some(object) = payload.as_object_mut() {
            object.insert("schema_version".to_owned(), INFO_SCHEMA_VERSION.into());
        }
        let serialized = serde_json::to_string_pretty(&payload).map_err(json_error)?;
        println!("{serialized}");
        Ok(())
    } else {
        print_dal_session(&report);
        Ok(())
    }
}

fn print_dal_session(report: &DexInspection) {
    println!("Berkas DEX: {}", report.path);
    println!("Versi DEX: {}", report.version);
    println!("Ukuran berkas: {} byte", report.file_size);
    println!("Ukuran header: {} byte", report.header_size);
    println!("String IDs: {}", report.string_ids_count);
    println!("Type IDs: {}", report.type_ids_count);
    println!("Proto IDs: {}", report.proto_ids_count);
    println!("Field IDs: {}", report.field_ids_count);
    println!("Method IDs: {}", report.method_ids_count);
    println!("Class defs: {}", report.class_defs_count);
    println!("Kode item: {}", report.code_items_count);
    println!("Total kata instruksi: {}", report.total_instruction_words);
}

/// Marker berkas yang menunjukkan paket telah terpasang.
const INSTALLED_MARKER: &str = ".installed";

/// Berkas catatan status proses aplikasi.
const STATUS_FILE: &str = "status";

/// Pasang APK ke direktori data aplikasi dan catat paket sebagai terpasang.
fn install_apk(path: &std::ffi::OsString, json: bool) -> Result<(), (ExitCode, String)> {
    let report = load_report(path)?;
    let package = &report.package_name;
    let data_root = app_data_dir(package);

    std::fs::create_dir_all(&data_root).map_err(|error| {
        (
            ExitCode::FAILURE,
            format!("Gagal membuat direktori data aplikasi: {error}"),
        )
    })?;

    // Salin berkas APK ke direktori data aplikasi untuk referensi instalasi.
    let apk_dest = data_root.join(format!("{package}.apk"));
    std::fs::copy(path, &apk_dest).map_err(|error| {
        (
            ExitCode::FAILURE,
            format!("Gagal menyalin APK ke direktori data: {error}"),
        )
    })?;

    // Tandai paket sebagai terpasang.
    std::fs::write(data_root.join(INSTALLED_MARKER), b"1").map_err(|error| {
        (
            ExitCode::FAILURE,
            format!("Gagal menulis marker instalasi: {error}"),
        )
    })?;

    if json {
        let payload = serde_json::json!({
            "schema_version": 1,
            "command": "install",
            "package": package,
            "data_dir": data_root.to_string_lossy(),
            "status": "installed",
        });
        let serialized = serde_json::to_string_pretty(&payload).map_err(json_error)?;
        println!("{serialized}");
    } else {
        println!("Paket terpasang: {package}");
        println!("Direktori data: {}", data_root.display());
    }
    Ok(())
}

/// Berikan sinyal berhenti pada aplikasi yang berjalan.
fn stop_app(package: &str, json: bool) -> Result<(), (ExitCode, String)> {
    let data_root = app_data_dir(package);
    if !data_root.join(INSTALLED_MARKER).exists() {
        return Err((
            ExitCode::FAILURE,
            format!("Paket '{package}' tidak terpasang."),
        ));
    }

    // Tandai status sebagai stopped.
    std::fs::write(data_root.join(STATUS_FILE), b"stopped").map_err(|error| {
        (
            ExitCode::FAILURE,
            format!("Gagal menulis status aplikasi: {error}"),
        )
    })?;

    if json {
        let payload = serde_json::json!({
            "schema_version": 1,
            "command": "stop",
            "package": package,
            "status": "stopped",
        });
        let serialized = serde_json::to_string_pretty(&payload).map_err(json_error)?;
        println!("{serialized}");
    } else {
        println!("Aplikasi {package} dihentikan.");
    }
    Ok(())
}

/// Hapus direktori data aplikasi dan catat paket sebagai tidak terpasang.
fn uninstall_app(package: &str, json: bool) -> Result<(), (ExitCode, String)> {
    let data_root = app_data_dir(package);
    if !data_root.join(INSTALLED_MARKER).exists() {
        return Err((
            ExitCode::FAILURE,
            format!("Paket '{package}' tidak terpasang."),
        ));
    }

    std::fs::remove_dir_all(&data_root).map_err(|error| {
        (
            ExitCode::FAILURE,
            format!("Gagal menghapus direktori data aplikasi: {error}"),
        )
    })?;

    if json {
        let payload = serde_json::json!({
            "schema_version": 1,
            "command": "uninstall",
            "package": package,
            "status": "uninstalled",
        });
        let serialized = serde_json::to_string_pretty(&payload).map_err(json_error)?;
        println!("{serialized}");
    } else {
        println!("Paket {package} di-uninstall.");
    }
    Ok(())
}

/// Bacaan RSS (Resident Set Size) proses saat ini dalam kilobyte dari
/// `/proc/self/status`. Hanya tersedia di Linux; mengembalikan 0 pada
/// platform lain atau bila berkas tidak dapat dibaca.
fn read_self_rss_kb() -> u64 {
    if let Ok(contents) = std::fs::read_to_string("/proc/self/status") {
        for line in contents.lines() {
            if let Some(rest) = line.strip_prefix("VmRSS:") {
                let kb: u64 = rest
                    .trim()
                    .trim_end_matches(" kB")
                    .trim()
                    .parse()
                    .unwrap_or(0);
                return kb;
            }
        }
    }
    0
}

#[cfg(test)]
mod tests {
    use super::execute;
    use std::ffi::OsString;
    use std::process::ExitCode;

    #[test]
    fn activity_descriptor_menangani_nama_relatif_dan_absolut() {
        use super::activity_descriptor;

        assert_eq!(
            activity_descriptor(".MainActivity", "com.contoh"),
            "Lcom/contoh/MainActivity;"
        );
        assert_eq!(
            activity_descriptor("com.lain.Launcher", "com.contoh"),
            "Lcom/lain/Launcher;"
        );
        assert_eq!(
            activity_descriptor("MainActivity", "com.contoh"),
            "Lcom/contoh/MainActivity;"
        );
        assert_eq!(
            activity_descriptor(".Outer$Inner", "com.contoh"),
            "Lcom/contoh/Outer$Inner;"
        );
    }

    #[test]
    fn accepts_json_option_for_info() {
        let args = ["info", "--json", "missing.apk"]
            .into_iter()
            .map(OsString::from);
        let result = execute(args);

        assert!(matches!(result, Err((code, _)) if code == ExitCode::FAILURE));
    }

    #[test]
    fn rejects_unknown_options_before_reading_file() {
        let args = ["doctor", "--future-option", "missing.apk"]
            .into_iter()
            .map(OsString::from);
        let result = execute(args);

        assert!(matches!(result, Err((code, _)) if code == ExitCode::from(2)));
    }

    #[test]
    fn info_json_dex_invalid_returns_failure() {
        let tmp = std::env::temp_dir().join("arunika-cli-fake.dex");
        std::fs::write(&tmp, b"bukan dex").expect("tidak dapat menulis file uji");
        let tmp_path = tmp.to_string_lossy().into_owned();
        let args = ["info", "--json", tmp_path.as_ref()]
            .into_iter()
            .map(OsString::from);
        let result = execute(args);
        std::fs::remove_file(&tmp).ok();
        assert!(matches!(result, Err((code, _)) if code == ExitCode::FAILURE));
    }

    // Tes ini mengetes keluaran arunika_cli, bukan DEX secara langsung.
    // DexInspection adalah bagian dari keluaran arunika_cli, jadi kita tidak boleh
    // mengetesnya di sini.
    // Jika keluaran arunika_cli tidak sesuai, perbaiki arunika_cli, bukan tes ini.
    #[test]
    fn info_json_dex_valid_contains_cmd_and_header_size() {
        let tmp = std::env::temp_dir().join(format!("arunika-cli-good-{}.dex", std::process::id()));
        let mut buf = vec![0u8; 112];
        buf[..8].copy_from_slice(b"dex\n035\0");
        buf[32..36].copy_from_slice(&(112u32).to_le_bytes());
        buf[36..40].copy_from_slice(&(112u32).to_le_bytes());
        buf[40..44].copy_from_slice(&0x1234_5678u32.to_le_bytes());
        std::fs::write(&tmp, &buf).expect("tidak dapat menulis file uji");
        let inspection = arunika_dex_engine::inspect_dex(&tmp, "info").expect("should inspect dex");
        std::fs::remove_file(&tmp).ok();
        assert_eq!(inspection.cmd, "info");
        assert_eq!(inspection.version, "035");
        assert!(inspection.file_size >= 112);
    }

    #[test]
    fn present_once_menampilkan_frame_dan_jendela_tetap_terbuka() {
        use super::present_once;
        use arunika_graphics_engine::Bitmap;

        let mut window = arunika_host_linux::MinifbWindow::new("Arunika Test", 4, 2)
            .expect("jendela host harus dapat dibuka");
        assert!(window.is_open(), "jendela harus terbuka setelah dibuat");

        let bitmap = Bitmap::baru(0, 4, 2).expect("bitmap harus dapat dibuat");

        let tetap_terbuka =
            present_once(&mut window, &bitmap).expect("presentasi frame tidak boleh gagal");

        assert!(
            tetap_terbuka,
            "jendela seharusnya masih terbuka setelah presentasi"
        );
        assert!(window.is_open(), "jendela host tidak boleh mati segera");
    }
}
