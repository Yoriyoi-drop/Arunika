//! State Machine Fuzz - Pengujian berstatus (stateful sequence).
//!
//! Membuat program pengujian sebagai rangkaian aksi, bukan cuma satu file:
//! INSTALL -> LAUNCH -> CREATE_ACTIVITY -> ALLOCATE_RESOURCES -> RESIZE_WINDOW
//! -> BACKGROUND -> RESUME -> REPEAT -> DESTROY_ACTIVITY -> WAIT_FOR_QUIESCENCE
//! -> MEASURE_RESIDUALS

use rand::{Rng, thread_rng};
use serde::{Deserialize, Serialize};

/// Status aktivitas dalam state machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ActivityState {
    NotInstalled,
    Installed,
    Created,
    Started,
    Resumed,
    Paused,
    Stopped,
    Destroyed,
}

/// Aksi dalam state machine fuzzing.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum Action {
    Install,
    Launch,
    CreateActivity,
    AllocateResources { size_mib: u64 },
    ResizeWindow { width: u32, height: u32 },
    Background,
    Resume,
    Pause,
    Repeat { count: u64 },
    DestroyActivity,
    WaitForQuiescence,
    MeasureResiduals,
    SendIntent { action: String },
    BroadcastEvent { event: String },
    KillProcess,
    CrashActivity,
}

/// Satu langkah dalam urutan state machine.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Step {
    pub action: Action,
    pub timeout_ms: u64,
    pub expected_state: Option<ActivityState>,
    pub check_resources: bool,
}

/// Urutan langkah state machine.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StateMachineSequence {
    pub name: String,
    pub steps: Vec<Step>,
    pub repeat_count: u64,
    pub timeout_secs: u64,
    pub description: String,
}

/// Hasil eksekusi state machine sequence.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SequenceResult {
    pub sequence_name: String,
    pub success: bool,
    pub steps_completed: u64,
    pub total_steps: u64,
    pub final_state: ActivityState,
    pub duration_ms: u64,
    pub anomalies: Vec<AnomalySignal>,
    pub error_message: Option<String>,
}

/// Sinyal anomali dari state machine.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum AnomalySignal {
    StateTransitionError {
        from: ActivityState,
        to: ActivityState,
    },
    ResourceLeak {
        resource_type: String,
        delta: i64,
    },
    Timeout {
        step: String,
        timeout_ms: u64,
    },
    Crash {
        step: String,
        message: String,
    },
    ResidualMemory {
        mib: f64,
    },
}

/// Generator state machine sequence.
pub struct StateMachineGenerator {
    rng: rand::rngs::ThreadRng,
    templates: Vec<StateMachineSequence>,
}

impl StateMachineGenerator {
    /// Buat generator baru.
    pub fn new() -> Self {
        Self {
            rng: thread_rng(),
            templates: Self::default_templates(),
        }
    }

    /// Dapatkan template default.
    fn default_templates() -> Vec<StateMachineSequence> {
        vec![
            StateMachineSequence {
                name: "basic_lifecycle".to_string(),
                steps: vec![
                    Step {
                        action: Action::Install,
                        timeout_ms: 5000,
                        expected_state: Some(ActivityState::Installed),
                        check_resources: false,
                    },
                    Step {
                        action: Action::Launch,
                        timeout_ms: 3000,
                        expected_state: Some(ActivityState::Created),
                        check_resources: false,
                    },
                    Step {
                        action: Action::CreateActivity,
                        timeout_ms: 2000,
                        expected_state: Some(ActivityState::Started),
                        check_resources: true,
                    },
                    Step {
                        action: Action::Resume,
                        timeout_ms: 2000,
                        expected_state: Some(ActivityState::Resumed),
                        check_resources: true,
                    },
                    Step {
                        action: Action::Pause,
                        timeout_ms: 1000,
                        expected_state: Some(ActivityState::Paused),
                        check_resources: true,
                    },
                    Step {
                        action: Action::Pause,
                        timeout_ms: 1000,
                        expected_state: Some(ActivityState::Stopped),
                        check_resources: true,
                    },
                    Step {
                        action: Action::DestroyActivity,
                        timeout_ms: 2000,
                        expected_state: Some(ActivityState::Destroyed),
                        check_resources: true,
                    },
                    Step {
                        action: Action::MeasureResiduals,
                        timeout_ms: 1000,
                        expected_state: None,
                        check_resources: true,
                    },
                ],
                repeat_count: 1,
                timeout_secs: 30,
                description: "Basic activity lifecycle test".to_string(),
            },
            StateMachineSequence {
                name: "stress_lifecycle".to_string(),
                steps: vec![
                    Step {
                        action: Action::Install,
                        timeout_ms: 5000,
                        expected_state: Some(ActivityState::Installed),
                        check_resources: false,
                    },
                    Step {
                        action: Action::Repeat { count: 100 },
                        timeout_ms: 30000,
                        expected_state: None,
                        check_resources: true,
                    },
                    Step {
                        action: Action::MeasureResiduals,
                        timeout_ms: 2000,
                        expected_state: None,
                        check_resources: true,
                    },
                    Step {
                        action: Action::DestroyActivity,
                        timeout_ms: 2000,
                        expected_state: Some(ActivityState::Destroyed),
                        check_resources: true,
                    },
                ],
                repeat_count: 1,
                timeout_secs: 120,
                description: "Stress test with 100 create/destroy cycles".to_string(),
            },
            StateMachineSequence {
                name: "resource_pressure".to_string(),
                steps: vec![
                    Step {
                        action: Action::Install,
                        timeout_ms: 5000,
                        expected_state: Some(ActivityState::Installed),
                        check_resources: false,
                    },
                    Step {
                        action: Action::Launch,
                        timeout_ms: 3000,
                        expected_state: Some(ActivityState::Created),
                        check_resources: false,
                    },
                    Step {
                        action: Action::AllocateResources { size_mib: 500 },
                        timeout_ms: 3000,
                        expected_state: Some(ActivityState::Resumed),
                        check_resources: true,
                    },
                    Step {
                        action: Action::ResizeWindow {
                            width: 1920,
                            height: 1080,
                        },
                        timeout_ms: 2000,
                        expected_state: Some(ActivityState::Resumed),
                        check_resources: true,
                    },
                    Step {
                        action: Action::Background,
                        timeout_ms: 1000,
                        expected_state: Some(ActivityState::Paused),
                        check_resources: true,
                    },
                    Step {
                        action: Action::Resume,
                        timeout_ms: 2000,
                        expected_state: Some(ActivityState::Resumed),
                        check_resources: true,
                    },
                    Step {
                        action: Action::MeasureResiduals,
                        timeout_ms: 2000,
                        expected_state: None,
                        check_resources: true,
                    },
                ],
                repeat_count: 1,
                timeout_secs: 60,
                description: "Resource pressure test".to_string(),
            },
        ]
    }

    /// Generate sequence acak.
    pub fn generate_random(&mut self) -> StateMachineSequence {
        let template_idx = self.rng.gen_range(0..self.templates.len());
        let template = &self.templates[template_idx];

        let mut steps = template.steps.clone();

        // Acak beberapa parameter
        for step in steps.iter_mut() {
            match step.action {
                Action::AllocateResources { ref mut size_mib } => {
                    *size_mib = self.rng.gen_range(10..=2000);
                }
                Action::ResizeWindow {
                    ref mut width,
                    ref mut height,
                } => {
                    *width = self.rng.gen_range(320..=1920);
                    *height = self.rng.gen_range(240..=1080);
                }
                Action::Repeat { ref mut count } => {
                    *count = self.rng.gen_range(1..=500);
                }
                _ => {}
            }
        }

        let repeat_count = self.rng.gen_range(1..=10);

        StateMachineSequence {
            name: format!("{}_random_{}", template.name, self.rng.gen_range(0..=9999)),
            steps,
            repeat_count,
            timeout_secs: template.timeout_secs * 2,
            description: format!("Randomized variant of {}", template.name),
        }
    }

    /// Generate sequence dengan pola tertentu.
    pub fn generate_pattern(&mut self, pattern: &str) -> Option<StateMachineSequence> {
        match pattern {
            "basic" => Some(self.templates[0].clone()),
            "stress" => Some(self.templates[1].clone()),
            "resource" => Some(self.templates[2].clone()),
            "random" => Some(self.generate_random()),
            _ => None,
        }
    }

    /// Dapatkan daftar template yang tersedia.
    pub fn list_templates(&self) -> Vec<&str> {
        self.templates.iter().map(|t| t.name.as_str()).collect()
    }
}

/// Executor state machine sequence.
pub struct StateMachineExecutor {
    current_state: ActivityState,
    resource_tracker: ResourceTracker,
}

impl StateMachineExecutor {
    /// Buat executor baru.
    pub fn new() -> Self {
        Self {
            current_state: ActivityState::NotInstalled,
            resource_tracker: ResourceTracker::new(),
        }
    }

    /// Eksekusi satu sequence.
    pub fn execute(&mut self, sequence: &StateMachineSequence) -> Result<SequenceResult, String> {
        let start_time = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();

        let mut steps_completed = 0;
        let mut anomalies = Vec::new();

        for _repeat in 0..sequence.repeat_count {
            for step in &sequence.steps {
                let step_result = self.execute_step(step)?;
                steps_completed += 1;

                if let Some(anomaly) = step_result.anomaly {
                    anomalies.push(anomaly);
                }

                // Update state berdasarkan action
                self.update_state(&step.action);

                // Cek resource jika diperlukan
                if step.check_resources {
                    let resource_anomaly = self.check_resources();
                    if let Some(anomaly) = resource_anomaly {
                        anomalies.push(anomaly);
                    }
                }
            }
        }

        let end_time = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();

        Ok(SequenceResult {
            sequence_name: sequence.name.clone(),
            success: true,
            steps_completed,
            total_steps: sequence.steps.len() as u64 * sequence.repeat_count,
            final_state: self.current_state,
            duration_ms: (end_time - start_time) * 1000,
            anomalies,
            error_message: None,
        })
    }

    /// Eksekusi satu step.
    fn execute_step(&mut self, step: &Step) -> Result<StepResult, String> {
        match &step.action {
            Action::Install => {
                self.current_state = ActivityState::Installed;
                Ok(StepResult { anomaly: None })
            }
            Action::Launch => {
                if self.current_state != ActivityState::Installed {
                    return Ok(StepResult {
                        anomaly: Some(AnomalySignal::StateTransitionError {
                            from: self.current_state,
                            to: ActivityState::Created,
                        }),
                    });
                }
                self.current_state = ActivityState::Created;
                Ok(StepResult { anomaly: None })
            }
            Action::CreateActivity => {
                if self.current_state != ActivityState::Created {
                    return Ok(StepResult {
                        anomaly: Some(AnomalySignal::StateTransitionError {
                            from: self.current_state,
                            to: ActivityState::Started,
                        }),
                    });
                }
                self.current_state = ActivityState::Started;
                Ok(StepResult { anomaly: None })
            }
            Action::AllocateResources { size_mib } => {
                self.resource_tracker.allocate(*size_mib);
                Ok(StepResult { anomaly: None })
            }
            Action::ResizeWindow { width, height } => {
                self.resource_tracker.resize_window(*width, *height);
                Ok(StepResult { anomaly: None })
            }
            Action::Background => {
                if self.current_state == ActivityState::Resumed {
                    self.current_state = ActivityState::Paused;
                }
                Ok(StepResult { anomaly: None })
            }
            Action::Pause => {
                if self.current_state == ActivityState::Resumed {
                    self.current_state = ActivityState::Paused;
                }
                Ok(StepResult { anomaly: None })
            }
            Action::Resume => {
                if self.current_state == ActivityState::Paused {
                    self.current_state = ActivityState::Resumed;
                }
                Ok(StepResult { anomaly: None })
            }
            Action::Repeat { count: _ } => {
                // Repeat ditangani di level sequence
                Ok(StepResult { anomaly: None })
            }
            Action::DestroyActivity => {
                self.current_state = ActivityState::Destroyed;
                self.resource_tracker.release_all();
                Ok(StepResult { anomaly: None })
            }
            Action::WaitForQuiescence => {
                // Simulasi tunggu quiescence
                std::thread::sleep(std::time::Duration::from_millis(100));
                Ok(StepResult { anomaly: None })
            }
            Action::MeasureResiduals => {
                let residual = self.resource_tracker.measure_residuals();
                let anomaly = if residual > 10.0 {
                    Some(AnomalySignal::ResidualMemory { mib: residual })
                } else {
                    None
                };
                Ok(StepResult { anomaly })
            }
            Action::SendIntent { action: _ } => Ok(StepResult { anomaly: None }),
            Action::BroadcastEvent { event: _ } => Ok(StepResult { anomaly: None }),
            Action::KillProcess => {
                self.current_state = ActivityState::Destroyed;
                Ok(StepResult { anomaly: None })
            }
            Action::CrashActivity => Ok(StepResult {
                anomaly: Some(AnomalySignal::Crash {
                    step: "CrashActivity".to_string(),
                    message: "Activity crashed during execution".to_string(),
                }),
            }),
        }
    }

    /// Update state setelah action.
    fn update_state(&mut self, action: &Action) {
        match action {
            Action::Install => self.current_state = ActivityState::Installed,
            Action::Launch => self.current_state = ActivityState::Created,
            Action::CreateActivity => self.current_state = ActivityState::Started,
            Action::Resume => self.current_state = ActivityState::Resumed,
            Action::Pause => self.current_state = ActivityState::Paused,
            Action::DestroyActivity => self.current_state = ActivityState::Destroyed,
            _ => {}
        }
    }

    /// Cek resource untuk anomaly.
    fn check_resources(&self) -> Option<AnomalySignal> {
        let residual = self.resource_tracker.measure_residuals();
        if residual > 50.0 {
            Some(AnomalySignal::ResidualMemory { mib: residual })
        } else {
            None
        }
    }
}

/// Hasil eksekusi satu step.
#[derive(Debug, Clone)]
struct StepResult {
    anomaly: Option<AnomalySignal>,
}

/// Tracker resource untuk state machine.
#[derive(Debug, Clone)]
struct ResourceTracker {
    allocated_mib: f64,
    window_width: u32,
    window_height: u32,
    fd_count: u64,
    thread_count: u64,
}

impl ResourceTracker {
    pub fn new() -> Self {
        Self {
            allocated_mib: 0.0,
            window_width: 800,
            window_height: 600,
            fd_count: 10,
            thread_count: 5,
        }
    }

    pub fn allocate(&mut self, size_mib: u64) {
        self.allocated_mib += size_mib as f64;
    }

    pub fn resize_window(&mut self, width: u32, height: u32) {
        self.window_width = width;
        self.window_height = height;
    }

    pub fn release_all(&mut self) {
        self.allocated_mib = 0.0;
        self.fd_count = 10;
        self.thread_count = 5;
    }

    pub fn measure_residuals(&self) -> f64 {
        self.allocated_mib
    }
}

impl Default for StateMachineGenerator {
    fn default() -> Self {
        Self::new()
    }
}

impl Default for StateMachineExecutor {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generate_and_execute_basic() {
        let mut generator = StateMachineGenerator::new();
        let mut executor = StateMachineExecutor::new();

        let sequence = generator.generate_pattern("basic").unwrap();
        let result = executor.execute(&sequence).unwrap();

        assert!(result.success);
        assert_eq!(result.final_state, ActivityState::Destroyed);
        assert!(result.steps_completed > 0);
    }

    #[test]
    fn generate_random_sequence() {
        let mut generator = StateMachineGenerator::new();
        let sequence = generator.generate_random();

        assert!(!sequence.name.is_empty());
        assert!(!sequence.steps.is_empty());
        assert!(sequence.repeat_count >= 1);
    }

    #[test]
    fn stress_lifecycle() {
        let mut generator = StateMachineGenerator::new();
        let mut executor = StateMachineExecutor::new();

        let sequence = generator.generate_pattern("stress").unwrap();
        let result = executor.execute(&sequence).unwrap();

        assert!(result.success);
        assert_eq!(result.final_state, ActivityState::Destroyed);
    }

    #[test]
    fn resource_pressure() {
        let mut generator = StateMachineGenerator::new();
        let mut executor = StateMachineExecutor::new();

        let sequence = generator.generate_pattern("resource").unwrap();
        let result = executor.execute(&sequence).unwrap();

        assert!(result.success);
    }

    #[test]
    fn list_templates() {
        let generator = StateMachineGenerator::new();
        let templates = generator.list_templates();
        assert!(templates.len() >= 3);
        assert!(templates.contains(&"basic_lifecycle"));
        assert!(templates.contains(&"stress_lifecycle"));
        assert!(templates.contains(&"resource_pressure"));
    }
}
