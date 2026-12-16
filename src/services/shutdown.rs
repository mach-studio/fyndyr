//! Orderly exit waits for file jobs and every scheduled filesystem mutation.
use std::collections::HashSet;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ShutdownPhase {
    #[default]
    Running,
    Confirming,
    Waiting,
    Exiting,
}

#[derive(Debug, Default)]
pub struct Shutdown {
    pub phase: ShutdownPhase,
    mutations: HashSet<u64>,
    next_mutation: u64,
}

impl Shutdown {
    pub fn is_active(&self) -> bool {
        self.phase != ShutdownPhase::Running
    }

    pub fn pending_mutations(&self) -> usize {
        self.mutations.len()
    }

    /// Reserves an id before scheduling the worker, so a close request can't overtake work not yet polled.
    pub fn start_mutation(&mut self) -> Option<u64> {
        if self.is_active() {
            return None;
        }
        let id = self.next_mutation;
        self.next_mutation += 1;
        self.mutations.insert(id);
        Some(id)
    }

    /// Duplicate or unknown completions never retire another worker.
    pub fn finish_mutation(&mut self, id: u64) -> bool {
        self.mutations.remove(&id)
    }

    pub fn keep_open(&mut self) {
        if self.phase != ShutdownPhase::Exiting {
            self.phase = ShutdownPhase::Running;
        }
    }
}
