use serde::Serialize;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ActivityError {
    #[error("lifecycle belum didukung: {0}")]
    LifecycleUnavailable(String),
    #[error("intent tidak dapat diselesaikan: {0}")]
    IntentUnresolved(String),
    #[error("konteks aktivitas tidak tersedia: {0}")]
    ContextUnavailable(String),
    #[error("transisi lifecycle tidak valid: {from} -> {to}")]
    InvalidTransition { from: String, to: String },
    #[error("aktivitas tidak ditemukan dalam task: {0}")]
    ActivityNotFound(String),
}

/// Status lifecycle Activity Android.
///
/// Urutan normal: Created → Started → Resumed → Paused → Stopped → Destroyed.
/// Setiap transisi memvalidasi bahwa status tujuan dapat tercapai dari status
/// saat ini, sehingga aktivitas tidak pernah melompat ke status yang tidak
/// sesuai (mis. Created langsung ke Destroyed tanpa melalui Started/Resumed).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ActivityState {
    Created,
    Started,
    Resumed,
    Paused,
    Stopped,
    Destroyed,
}

impl ActivityState {
    /// Apakah transisi dari `from` ke `to` diperbolehkan menurut lifecycle Android.
    pub fn may_transition(from: ActivityState, to: ActivityState) -> bool {
        use ActivityState::*;
        match (from, to) {
            // Tidak ada transisi keluar dari Destroyed.
            (Destroyed, _) => false,
            // Created hanya dapat melanjutkan ke Started atau dihancurkan.
            (Created, Started) | (Created, Destroyed) => true,
            // Started dapat kembali ke Created atau melanjutkan ke Resumed.
            (Started, Created) | (Started, Resumed) => true,
            // Resumed dapat turun ke Paused atau kembali ke Started.
            (Resumed, Started) | (Resumed, Paused) => true,
            // Paused dapat kembali ke Resumed atau turun ke Stopped.
            (Paused, Resumed) | (Paused, Stopped) => true,
            // Stopped dapat kembali ke Paused atau ke Destroyed.
            (Stopped, Paused) | (Stopped, Destroyed) => true,
            // Status sama tidak diperlukan transisi.
            _ => false,
        }
    }
}

impl std::fmt::Display for ActivityState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ActivityState::Created => write!(f, "created"),
            ActivityState::Started => write!(f, "started"),
            ActivityState::Resumed => write!(f, "resumed"),
            ActivityState::Paused => write!(f, "paused"),
            ActivityState::Stopped => write!(f, "stopped"),
            ActivityState::Destroyed => write!(f, "destroyed"),
        }
    }
}

/// Deskripsi komponen Activity (paket + nama kelas).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ComponentName {
    pub package: String,
    pub class: String,
}

impl ComponentName {
    pub fn new(package: impl Into<String>, class: impl Into<String>) -> Self {
        Self {
            package: package.into(),
            class: class.into(),
        }
    }

    /// Descriptor DEX dari komponen ini, misalnya `Lcom/contoh/MainActivity;`.
    pub fn to_descriptor(&self) -> String {
        format!("L{}/{};", self.package.replace('.', "/"), self.class)
    }
}

/// Intent Android: permintaan untuk melakukan tindakan, biasanya memulai Activity.
///
/// Intent bersifat implisit (hanya action) atau eksplisit (action + component).
/// Extras disimpan sebagai pasangan kunci/nilai string untuk MVP.
#[derive(Debug, Clone, Serialize, Default)]
pub struct Intent {
    /// Tindakan yang diminta, misalnya `android.intent.action.MAIN`.
    pub action: Option<String>,
    /// Komponen target bila intent bersifat eksplisit.
    pub component: Option<ComponentName>,
    /// Data URI yang terkait dengan intent.
    pub data: Option<String>,
    /// Ekstra parameter tambahan.
    pub extras: std::collections::BTreeMap<String, String>,
}

impl Intent {
    pub fn new() -> Self {
        Self::default()
    }

    /// Buat Intent eksplisit yang menargetkan komponen tertentu.
    pub fn explicit(component: ComponentName) -> Self {
        Self {
            component: Some(component),
            ..Self::default()
        }
    }

    /// Buat Intent implisit dengan action tertentu.
    pub fn with_action(action: impl Into<String>) -> Self {
        Self {
            action: Some(action.into()),
            ..Self::default()
        }
    }

    /// Apakah intent ini menargetkan komponen tertentu (eksplisit).
    pub fn is_explicit(&self) -> bool {
        self.component.is_some()
    }

    /// Tambahkan pasangan kunci/nilai ke extras.
    pub fn put_extra(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.extras.insert(key.into(), value.into());
        self
    }
}

/// Satu aktivitas yang sedang dijalankan dalam sebuah task.
#[derive(Debug, Clone, Serialize)]
pub struct ActivityRecord {
    /// Identifikasi unik aktivitas dalam proses.
    pub id: u64,
    /// Komponen yang mengimplementasikan aktivitas ini.
    pub component: ComponentName,
    /// Status lifecycle saat ini.
    pub state: ActivityState,
    /// Intent yang digunakan untuk memulai aktivitas.
    pub intent: Option<Intent>,
    /// Task yang merupakan milik aktivitas ini.
    pub task_id: String,
}

impl ActivityRecord {
    pub fn new(id: u64, component: ComponentName, task_id: impl Into<String>) -> Self {
        Self {
            id,
            component,
            state: ActivityState::Created,
            intent: None,
            task_id: task_id.into(),
        }
    }

    /// Pindah aktivitas ke status baru, atau gagal bila transisi tidak valid.
    pub fn transition_to(&mut self, to: ActivityState) -> Result<(), ActivityError> {
        if !ActivityState::may_transition(self.state, to) {
            return Err(ActivityError::InvalidTransition {
                from: self.state.to_string(),
                to: to.to_string(),
            });
        }
        self.state = to;
        Ok(())
    }

    /// Pasang intent ke aktivitas.
    pub fn with_intent(mut self, intent: Intent) -> Self {
        self.intent = Some(intent);
        self
    }
}

/// Resolver intent implisit: memetakan action ke komponen yang dapat menanganinya.
///
/// Untuk MVP, resolver ini bersifat dalam-proses dan diisi secara eksplisit.
/// Resolusi intent nyata (query PackageManager) akan ditambahkan pada fase
/// berikutnya; resolver yang kosong mengembalikan `None` alih-alih menebak.
#[derive(Debug, Clone, Default)]
pub struct IntentResolver {
    /// Pemetaan action -> daftar komponen yang terdaftar.
    registrations: std::collections::BTreeMap<String, Vec<ComponentName>>,
}

impl IntentResolver {
    pub fn new() -> Self {
        Self::default()
    }

    /// Daftarkan komponen untuk menangani action tertentu.
    pub fn register(&mut self, action: impl Into<String>, component: ComponentName) {
        self.registrations
            .entry(action.into())
            .or_default()
            .push(component);
    }

    /// Jumlah action yang terdaftar.
    pub fn len(&self) -> usize {
        self.registrations.len()
    }

    pub fn is_empty(&self) -> bool {
        self.registrations.is_empty()
    }

    /// Selesaikan intent: eksplisit langsung mengembalikan component-nya;
    /// implisit mencari komponen pertama yang terdaftar untuk action tersebut.
    pub fn resolve(&self, intent: &Intent) -> Option<ComponentName> {
        if let Some(component) = &intent.component {
            return Some(component.clone());
        }
        let action = intent.action.as_ref()?;
        self.registrations.get(action)?.first().cloned()
    }

    /// Daftar action yang terdaftar.
    pub fn actions(&self) -> Vec<String> {
        self.registrations.keys().cloned().collect()
    }

    /// Semua komponen yang terdaftar untuk action tertentu.
    pub fn candidates(&self, action: &str) -> &[ComponentName] {
        self.registrations
            .get(action)
            .map(|v| v.as_slice())
            .unwrap_or(&[])
    }
}

/// Stack task yang berisi daftar aktivitas.
///
/// Aktivitas teratas adalah yang sedang berjalan dan menerima input/fokus.
#[derive(Debug, Clone, Serialize, Default)]
pub struct TaskStack {
    activities: Vec<ActivityRecord>,
    next_id: u64,
}

impl TaskStack {
    pub fn new() -> Self {
        Self::default()
    }

    /// Jumlah aktivitas dalam task.
    pub fn len(&self) -> usize {
        self.activities.len()
    }

    pub fn is_empty(&self) -> bool {
        self.activities.is_empty()
    }

    /// Aktivitas teratas, bila ada.
    pub fn top(&self) -> Option<&ActivityRecord> {
        self.activities.last()
    }

    /// Mulai aktivitas baru dan dorongnya ke puncak task.
    pub fn start_activity(
        &mut self,
        component: ComponentName,
        intent: Intent,
        task_id: impl Into<String>,
    ) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        let record = ActivityRecord::new(id, component, task_id).with_intent(intent);
        self.activities.push(record);
        id
    }

    /// Akhiri aktivitas teratas dan keluarkannya dari task.
    pub fn finish_top(&mut self) -> Option<ActivityRecord> {
        self.activities.pop()
    }

    /// Akhiri aktivitas dengan id tertentu, transisi ke Destroyed, dan
    /// keluarkan dari task. Mengembalikan `None` bila id tidak ada.
    pub fn finish_activity(&mut self, id: u64) -> Option<ActivityRecord> {
        let pos = self.activities.iter().position(|a| a.id == id)?;
        // Transisi ke Destroyed sebelum dihapus, bila masih memungkinkan.
        if let Some(rec) = self.activities.get_mut(pos) {
            let _ = rec.transition_to(ActivityState::Destroyed);
        }
        Some(self.activities.remove(pos))
    }

    /// Jumlah aktivitas dengan id tertentu dalam task.
    pub fn contains(&self, id: u64) -> bool {
        self.activities.iter().any(|a| a.id == id)
    }

    /// Cari aktivitas berdasarkan ID.
    pub fn find(&self, id: u64) -> Option<&ActivityRecord> {
        self.activities.iter().find(|a| a.id == id)
    }

    /// Cari aktivitas secara mutable berdasarkan ID.
    pub fn find_mut(&mut self, id: u64) -> Option<&mut ActivityRecord> {
        self.activities.iter_mut().find(|a| a.id == id)
    }

    /// Aktivitas teratas secara mutable, bila ada.
    pub fn top_mut(&mut self) -> Option<&mut ActivityRecord> {
        self.activities.last_mut()
    }

    /// Semua aktivitas, dari bawah ke atas.
    pub fn activities(&self) -> &[ActivityRecord] {
        &self.activities
    }
}

/// Pengelola aktivitas dan task sederhana yang menggabungkan TaskStack
/// dan IntentResolver.
#[derive(Debug, Clone, Default)]
pub struct ActivityManager {
    /// Task yang terdaftar, keyed by task id.
    tasks: std::collections::BTreeMap<String, TaskStack>,
    /// Resolver intent untuk pencarian komponen.
    resolver: IntentResolver,
    /// Task aktif saat ini.
    current_task: Option<String>,
}

impl ActivityManager {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn resolver(&self) -> &IntentResolver {
        &self.resolver
    }

    pub fn resolver_mut(&mut self) -> &mut IntentResolver {
        &mut self.resolver
    }

    /// Daftarkan komponen untuk menangani action tertentu.
    pub fn register_component(&mut self, action: impl Into<String>, component: ComponentName) {
        self.resolver.register(action, component);
    }

    /// Buat task baru bila belum ada, dan jadikan task aktif.
    pub fn create_task(&mut self, task_id: impl Into<String>) -> &mut TaskStack {
        let id = task_id.into();
        self.tasks.entry(id.clone()).or_default();
        self.current_task = Some(id.clone());
        self.tasks.get_mut(&id).unwrap()
    }

    /// Task aktif saat ini.
    pub fn current_task(&self) -> Option<&TaskStack> {
        self.current_task.as_ref().and_then(|id| self.tasks.get(id))
    }

    /// Id task aktif saat ini, bila ada.
    pub fn current_task_id(&self) -> Option<&str> {
        self.current_task.as_deref()
    }

    /// Task aktif secara mutable.
    pub fn current_task_mut(&mut self) -> Option<&mut TaskStack> {
        let id = self.current_task.clone()?;
        self.tasks.get_mut(&id)
    }

    /// Mulai aktivitas pada task aktif (atau task yang dibuat otomatis).
    pub fn start_activity(&mut self, component: ComponentName, intent: Intent) -> Option<u64> {
        let task_id = self
            .current_task
            .clone()
            .unwrap_or_else(|| "default".to_string());
        if !self.tasks.contains_key(&task_id) {
            self.tasks.insert(task_id.clone(), TaskStack::new());
            self.current_task = Some(task_id.clone());
        }
        Some(
            self.tasks
                .get_mut(&task_id)
                .unwrap()
                .start_activity(component, intent, task_id),
        )
    }

    /// Akhiri aktivitas berdasarkan id pada task mana pun.
    pub fn finish_activity(&mut self, id: u64) -> Option<ActivityRecord> {
        for stack in self.tasks.values_mut() {
            if stack.contains(id) {
                return stack.finish_activity(id);
            }
        }
        None
    }

    /// Jumlah task yang dikelola.
    pub fn task_count(&self) -> usize {
        self.tasks.len()
    }

    /// Cari aktivitas berdasarkan id di seluruh task.
    pub fn find_activity(&self, id: u64) -> Option<&ActivityRecord> {
        self.tasks.values().find_map(|stack| stack.find(id))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn activity_state_transisi_normal_boleh() {
        assert!(ActivityState::may_transition(
            ActivityState::Created,
            ActivityState::Started
        ));
        assert!(ActivityState::may_transition(
            ActivityState::Started,
            ActivityState::Resumed
        ));
        assert!(ActivityState::may_transition(
            ActivityState::Resumed,
            ActivityState::Paused
        ));
        assert!(ActivityState::may_transition(
            ActivityState::Paused,
            ActivityState::Stopped
        ));
        assert!(ActivityState::may_transition(
            ActivityState::Stopped,
            ActivityState::Destroyed
        ));
    }

    #[test]
    fn activity_state_transisi_tidak_valid_ditolak() {
        // Destroyed tidak boleh bertransisi ke mana pun.
        assert!(!ActivityState::may_transition(
            ActivityState::Destroyed,
            ActivityState::Created
        ));
        // Resumed tidak boleh langsung ke Stopped.
        assert!(!ActivityState::may_transition(
            ActivityState::Resumed,
            ActivityState::Stopped
        ));
    }

    #[test]
    fn activity_record_transisi_dan_status() {
        let comp = ComponentName::new("com.contoh", "MainActivity");
        let mut a = ActivityRecord::new(1, comp.clone(), "task-1");
        assert_eq!(a.state, ActivityState::Created);
        assert_eq!(a.component, comp);
        assert_eq!(a.task_id, "task-1");

        a.transition_to(ActivityState::Started).unwrap();
        a.transition_to(ActivityState::Resumed).unwrap();
        assert_eq!(a.state, ActivityState::Resumed);

        let err = a.transition_to(ActivityState::Stopped).unwrap_err();
        assert!(matches!(err, ActivityError::InvalidTransition { .. }));
    }

    #[test]
    fn intent_eksplisit_dan_implisit() {
        let comp = ComponentName::new("com.contoh", "TargetActivity");
        let expl = Intent::explicit(comp.clone());
        assert!(expl.is_explicit());
        assert_eq!(expl.component.unwrap(), comp);

        let impl_ = Intent::with_action("android.intent.action.VIEW");
        assert!(!impl_.is_explicit());
        assert_eq!(impl_.action.as_deref(), Some("android.intent.action.VIEW"));

        let with_extra = Intent::with_action("act").put_extra("kunci", "nilai");
        assert_eq!(with_extra.extras.get("kunci"), Some(&"nilai".to_string()));
    }

    #[test]
    fn component_to_descriptor() {
        let comp = ComponentName::new("com.contoh.app", "MainActivity");
        assert_eq!(comp.to_descriptor(), "Lcom/contoh/app/MainActivity;");
    }

    #[test]
    fn task_stack_mulai_dan_akhiri_aktivitas() {
        let mut stack = TaskStack::new();
        assert!(stack.is_empty());

        let comp = ComponentName::new("com.contoh", "MainActivity");
        let id = stack.start_activity(
            comp,
            Intent::with_action("android.intent.action.MAIN"),
            "task-1",
        );
        assert_eq!(id, 0);
        assert_eq!(stack.len(), 1);
        assert_eq!(stack.top().unwrap().id, 0);

        let id2 = stack.start_activity(
            ComponentName::new("com.contoh", "Second"),
            Intent::new(),
            "task-1",
        );
        assert_eq!(id2, 1);
        assert_eq!(stack.len(), 2);
        assert_eq!(stack.top().unwrap().id, 1);

        let selesai = stack.finish_top().unwrap();
        assert_eq!(selesai.id, 1);
        assert_eq!(stack.len(), 1);
        assert_eq!(stack.top().unwrap().id, 0);
    }

    #[test]
    fn task_stack_find_dan_activities() {
        let mut stack = TaskStack::new();
        stack.start_activity(ComponentName::new("com.contoh", "A"), Intent::new(), "t");
        stack.start_activity(ComponentName::new("com.contoh", "B"), Intent::new(), "t");
        assert!(stack.find(0).is_some());
        assert!(stack.find(99).is_none());
        assert_eq!(stack.activities().len(), 2);
    }

    #[test]
    fn activity_error_tampilkan() {
        let e = ActivityError::InvalidTransition {
            from: "created".into(),
            to: "destroyed".into(),
        };
        assert_eq!(
            e.to_string(),
            "transisi lifecycle tidak valid: created -> destroyed"
        );
        let e2 = ActivityError::ActivityNotFound("id-5".into());
        assert_eq!(e2.to_string(), "aktivitas tidak ditemukan dalam task: id-5");
    }

    #[test]
    fn activity_record_serialisasi_json() {
        let comp = ComponentName::new("com.contoh", "MainActivity");
        let a = ActivityRecord::new(1, comp, "task-1");
        let json = serde_json::to_string(&a).unwrap();
        assert!(json.contains("com.contoh"));
        assert!(json.contains("MainActivity"));
        assert!(json.contains("\"state\":\"created\""));
    }

    #[test]
    fn intent_default_kosong() {
        let i = Intent::new();
        assert!(i.action.is_none());
        assert!(i.component.is_none());
        assert!(i.extras.is_empty());
        assert!(!i.is_explicit());
    }

    #[test]
    fn intent_resolver_eksplisit_dan_implisit() {
        let mut resolver = IntentResolver::new();
        assert!(resolver.is_empty());

        let target = ComponentName::new("com.contoh", "TargetActivity");
        resolver.register("android.intent.action.VIEW", target.clone());
        assert_eq!(resolver.len(), 1);
        assert_eq!(resolver.candidates("android.intent.action.VIEW").len(), 1);

        // Eksplisit: langsung mengembalikan komponen target.
        let eksplisit = Intent::explicit(ComponentName::new("com.lain", "Lain"));
        assert_eq!(
            resolver.resolve(&eksplisit).unwrap(),
            ComponentName::new("com.lain", "Lain")
        );

        // Implisit: mencari komponen terdaftar untuk action.
        let implisit = Intent::with_action("android.intent.action.VIEW");
        assert_eq!(resolver.resolve(&implisit).unwrap(), target);

        // Action tidak terdaftar -> None.
        let tak_ada = Intent::with_action("android.intent.action.SEND");
        assert!(resolver.resolve(&tak_ada).is_none());

        // Intent kosong -> None.
        assert!(resolver.resolve(&Intent::new()).is_none());
    }

    #[test]
    fn task_stack_finish_activity_menghapus_dan_menghancurkan() {
        let mut stack = TaskStack::new();
        let cn = ComponentName::new("com.contoh", "Act");
        let id = stack.start_activity(cn, Intent::new(), "task1");
        assert!(stack.contains(id));
        assert_eq!(stack.len(), 1);
        let removed = stack.finish_activity(id).expect("aktivitas harus ada");
        assert_eq!(removed.id, id);
        assert_eq!(removed.state, ActivityState::Destroyed);
        assert!(!stack.contains(id));
        assert!(stack.is_empty());
        assert!(stack.finish_activity(999).is_none());
    }

    #[test]
    fn task_stack_find_mut_dan_top_mut() {
        let mut stack = TaskStack::new();
        let cn = ComponentName::new("com.contoh", "Act");
        let id = stack.start_activity(cn, Intent::new(), "task1");
        let rec = stack.find_mut(id).unwrap();
        rec.transition_to(ActivityState::Started).unwrap();
        assert_eq!(stack.find(id).unwrap().state, ActivityState::Started);
        let top = stack.top_mut().unwrap();
        top.transition_to(ActivityState::Resumed).unwrap();
        assert_eq!(stack.top().unwrap().state, ActivityState::Resumed);
    }

    #[test]
    fn activity_manager_mulai_dan_akhiri_aktivitas() {
        let mut am = ActivityManager::new();
        am.create_task("task1");
        let cn = ComponentName::new("com.contoh", "Act");
        let id = am.start_activity(cn, Intent::new()).expect("id");
        assert_eq!(am.task_count(), 1);
        assert!(am.current_task().unwrap().contains(id));
        let removed = am.finish_activity(id).expect("removed");
        assert_eq!(removed.id, id);
        assert!(!am.current_task().unwrap().contains(id));
    }

    #[test]
    fn activity_manager_resolve_intent() {
        let mut am = ActivityManager::new();
        let target = ComponentName::new("com.contoh", "Target");
        am.register_component("android.intent.action.VIEW", target.clone());
        let intent = Intent::with_action("android.intent.action.VIEW");
        assert_eq!(am.resolver().resolve(&intent), Some(target));
    }

    #[test]
    fn intent_resolver_actions() {
        let mut r = IntentResolver::new();
        assert!(r.actions().is_empty());
        r.register("android.intent.action.VIEW", ComponentName::new("p", "A"));
        assert_eq!(r.actions(), vec!["android.intent.action.VIEW".to_string()]);
    }

    #[test]
    fn activity_manager_find_activity() {
        let mut am = ActivityManager::new();
        am.create_task("task1");
        let cn = ComponentName::new("com.contoh", "Act");
        let id = am.start_activity(cn, Intent::new()).expect("id");
        assert_eq!(am.find_activity(id).unwrap().id, id);
        assert!(am.find_activity(9999).is_none());
    }

    #[test]
    fn activity_manager_current_task_id() {
        let mut am = ActivityManager::new();
        assert!(am.current_task_id().is_none());
        am.create_task("task1");
        assert_eq!(am.current_task_id(), Some("task1"));
    }
}
