//! Target APK untuk kampanye fuzzing.
//!
//! Mendefinisikan metadata APK target termasuk path, package name,
//! launcher activity, dan karakteristik risiko.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Target APK yang akan diuji fuzzing.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApkTarget {
    /// Nama unik target.
    pub name: String,
    /// Path berkas APK.
    pub path: PathBuf,
    /// Nama paket Android.
    pub package_name: String,
    /// Launcher activity (optional).
    pub launcher_activity: Option<String>,
    /// Karakteristik risiko target.
    pub risk_profile: RiskProfile,
    /// Izin yang dideklarasikan manifest.
    pub declared_permissions: Vec<String>,
    /// Native library (.so) yang dimuat.
    pub native_libraries: Vec<String>,
    /// Fitur yang digunakan.
    pub features: Vec<String>,
}

/// Profil risiko target untuk prioritas kampanye.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RiskProfile {
    /// Rendah: aplikasi sederhana, sedikit native code.
    Low,
    /// Sedang: penggunaan JNI, native library, atau UI kompleks.
    Medium,
    /// Tinggi: native code intensif, JNI, sandbox-sensitive.
    High,
    /// Kritikal: native code, JNI, dan akses sistem yang luas.
    Critical,
}

/// Register target APK bawaan Arunika.
pub fn default_targets() -> Vec<ApkTarget> {
    vec![
        ApkTarget {
            name: "mcgg".to_string(),
            path: std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../mcgg.apk"),
            package_name: "com.mobilechess.mobapay".to_string(),
            launcher_activity: None,
            risk_profile: RiskProfile::Medium,
            declared_permissions: vec![
                "android.permission.INTERNET".to_string(),
                "android.permission.ACCESS_NETWORK_STATE".to_string(),
            ],
            native_libraries: vec![],
            features: vec!["ui".to_string(), "network".to_string()],
        },
        ApkTarget {
            name: "playstore".to_string(),
            path: std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../playstore.apk"),
            package_name: "com.android.vending".to_string(),
            launcher_activity: None,
            risk_profile: RiskProfile::Critical,
            declared_permissions: vec![
                "android.permission.INTERNET".to_string(),
                "android.permission.ACCESS_NETWORK_STATE".to_string(),
                "android.permission.READ_EXTERNAL_STORAGE".to_string(),
                "android.permission.WRITE_EXTERNAL_STORAGE".to_string(),
                "android.permission.INSTALL_PACKAGES".to_string(),
                "android.permission.DELETE_PACKAGES".to_string(),
            ],
            native_libraries: vec![
                "libvending.so".to_string(),
                "libplaystore_core.so".to_string(),
            ],
            features: vec![
                "ui".to_string(),
                "network".to_string(),
                "native".to_string(),
                "jni".to_string(),
                "storage".to_string(),
            ],
        },
    ]
}

impl Default for ApkTarget {
    fn default() -> Self {
        Self {
            name: "unknown".to_string(),
            path: PathBuf::new(),
            package_name: "unknown".to_string(),
            launcher_activity: None,
            risk_profile: RiskProfile::Low,
            declared_permissions: Vec::new(),
            native_libraries: Vec::new(),
            features: Vec::new(),
        }
    }
}
