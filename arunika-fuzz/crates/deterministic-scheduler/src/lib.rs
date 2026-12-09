//! Deterministic Scheduler - Scheduler deterministik untuk reproduksi race condition.
//!
//! Menggunakan virtual clock atau scheduler deterministik agar race condition
//! bisa direproduksi secara konsisten.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::time::SystemTime;

/// Event dalam scheduler deterministik.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScheduledEvent {
    pub id: u64,
    pub time: u64, // Virtual time in milliseconds
    pub worker_id: u64,
    pub action: String,
    pub priority: u64,
    pub depends_on: Vec<u64>,
}

/// Status event.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EventStatus {
    Pending,
    Executed,
    Skipped,
    Failed,
}

/// Scheduler deterministik.
pub struct DeterministicScheduler {
    events: BTreeMap<u64, Vec<ScheduledEvent>>, // Key: time
    event_index: HashMap<u64, ScheduledEvent>,
    next_id: u64,
    current_time: u64,
    executed_events: Vec<u64>,
    #[allow(dead_code)]
    max_events: usize,
    virtual_clock: bool,
}

impl DeterministicScheduler {
    /// Buat scheduler baru.
    pub fn new() -> Self {
        Self {
            events: BTreeMap::new(),
            event_index: HashMap::new(),
            next_id: 0,
            current_time: 0,
            executed_events: Vec::new(),
            max_events: 100000,
            virtual_clock: true,
        }
    }

    /// Buat scheduler dengan waktu nyata.
    pub fn new_real_time() -> Self {
        Self {
            events: BTreeMap::new(),
            event_index: HashMap::new(),
            next_id: 0,
            current_time: SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis() as u64,
            executed_events: Vec::new(),
            max_events: 100000,
            virtual_clock: false,
        }
    }

    /// Jadwalkan event.
    pub fn schedule(
        &mut self,
        worker_id: u64,
        action: String,
        delay_ms: u64,
        priority: u64,
        depends_on: Vec<u64>,
    ) -> u64 {
        let id = self.next_id;
        self.next_id += 1;

        let execute_time = if self.virtual_clock {
            self.current_time + delay_ms
        } else {
            SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis() as u64
                + delay_ms
        };

        let event = ScheduledEvent {
            id,
            time: execute_time,
            worker_id,
            action,
            priority,
            depends_on,
        };

        self.events
            .entry(execute_time)
            .or_default()
            .push(event.clone());
        self.event_index.insert(id, event);

        id
    }

    /// Jalankan event berikutnya.
    pub fn next_event(&mut self) -> Option<ScheduledEvent> {
        if self.events.is_empty() {
            return None;
        }

        // Dapatkan waktu terkecil
        let min_time = *self.events.keys().next()?;
        let events_at_time = self.events.get_mut(&min_time).unwrap();

        // Urutkan berdasarkan priority
        events_at_time.sort_by_key(|b| std::cmp::Reverse(b.priority));

        // Cari event pertama yang dependencies-nya sudah dieksekusi
        let event_idx = events_at_time.iter().position(|e| {
            e.depends_on
                .iter()
                .all(|dep| self.executed_events.contains(dep))
        });

        let event = if let Some(idx) = event_idx {
            events_at_time.remove(idx)
        } else {
            // Tidak ada event yang bisa dieksekusi (deadlock)
            return None;
        };

        // Jika tidak ada event lagi di waktu ini, hapus waktu
        if events_at_time.is_empty() {
            self.events.remove(&min_time);
        }

        self.event_index.remove(&event.id);
        self.executed_events.push(event.id);
        self.current_time = event.time;

        Some(event)
    }

    /// Jalankan semua event yang tersedia.
    pub fn run_all(&mut self) -> Vec<ScheduledEvent> {
        let mut executed = Vec::new();
        while let Some(event) = self.next_event() {
            executed.push(event);
        }
        executed
    }

    /// Cek apakah ada deadlock (event yang tersisa tapi tidak bisa dieksekusi).
    pub fn has_deadlock(&self) -> bool {
        if self.events.is_empty() {
            return false;
        }

        // Cek apakah semua event yang tersisa memiliki dependencies yang belum dieksekusi
        for events_at_time in self.events.values() {
            for event in events_at_time {
                let all_deps_met = event
                    .depends_on
                    .iter()
                    .all(|dep| self.executed_events.contains(dep));
                if all_deps_met {
                    return false; // Ada event yang bisa dieksekusi
                }
            }
        }

        true // Semua event terblokir (deadlock)
    }

    /// Dapatkan waktu saat ini.
    pub fn current_time(&self) -> u64 {
        self.current_time
    }

    /// Set waktu saat ini (untuk virtual clock).
    pub fn set_current_time(&mut self, time: u64) {
        self.current_time = time;
    }

    /// Dapatkan jumlah event yang tertunda.
    pub fn pending_events(&self) -> usize {
        self.events.values().map(|v| v.len()).sum()
    }

    /// Dapatkan jumlah event yang dieksekusi.
    pub fn executed_count(&self) -> usize {
        self.executed_events.len()
    }

    /// Reset scheduler.
    pub fn reset(&mut self) {
        self.events.clear();
        self.event_index.clear();
        self.next_id = 0;
        self.current_time = 0;
        self.executed_events.clear();
    }

    /// Dapatkan semua event yang telah dieksekusi.
    pub fn executed_events(&self) -> &[u64] {
        &self.executed_events
    }
}

impl Default for DeterministicScheduler {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schedule_and_execute() {
        let mut scheduler = DeterministicScheduler::new();

        let id1 = scheduler.schedule(1, "action1".to_string(), 100, 1, vec![]);
        let id2 = scheduler.schedule(2, "action2".to_string(), 200, 2, vec![]);
        let id3 = scheduler.schedule(3, "action3".to_string(), 100, 3, vec![id1]);

        assert_eq!(scheduler.pending_events(), 3);

        let event1 = scheduler.next_event().unwrap();
        assert_eq!(event1.id, id1);

        let event2 = scheduler.next_event().unwrap();
        assert_eq!(event2.id, id3); // id3 depends on id1, id2 has later time

        let event3 = scheduler.next_event().unwrap();
        assert_eq!(event3.id, id2);

        assert_eq!(scheduler.executed_count(), 3);
        assert_eq!(scheduler.pending_events(), 0);
    }

    #[test]
    fn deadlock_detection() {
        let mut scheduler = DeterministicScheduler::new();

        // Event A depends on B, Event B depends on A (deadlock)
        let id_a = scheduler.schedule(1, "event_a".to_string(), 100, 1, vec![]);
        let _id_b = scheduler.schedule(2, "event_b".to_string(), 200, 2, vec![id_a]);

        // Jalankan event A
        scheduler.next_event();

        // Sekarang event B harus bisa dieksekusi (depends on A which is executed)
        let event_b = scheduler.next_event();
        assert!(event_b.is_some());

        // Tidak ada deadlock
        assert!(!scheduler.has_deadlock());
    }

    #[test]
    fn priority_ordering() {
        let mut scheduler = DeterministicScheduler::new();

        let id_low = scheduler.schedule(1, "low".to_string(), 100, 1, vec![]);
        let id_high = scheduler.schedule(2, "high".to_string(), 100, 10, vec![]);

        // Event dengan prioritas tinggi harus dieksekusi dulu
        let first = scheduler.next_event().unwrap();
        assert_eq!(first.id, id_high);

        let second = scheduler.next_event().unwrap();
        assert_eq!(second.id, id_low);
    }

    #[test]
    fn reset_scheduler() {
        let mut scheduler = DeterministicScheduler::new();
        scheduler.schedule(1, "test".to_string(), 100, 1, vec![]);
        scheduler.next_event();

        scheduler.reset();
        assert_eq!(scheduler.pending_events(), 0);
        assert_eq!(scheduler.executed_count(), 0);
        assert_eq!(scheduler.current_time(), 0);
    }
}
