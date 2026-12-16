/// Counts requests of one kind; only the newest is current.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Generation(u64);

impl Generation {
    /// Starts a new request, making every earlier one stale, and returns its id.
    pub fn advance(&mut self) -> u64 {
        self.0 += 1;
        self.0
    }

    /// Returns whether an answer with this id belongs to the latest request.
    pub fn is_current(&self, id: u64) -> bool {
        id == self.0
    }

    /// Returns the latest request's id (0 before any request).
    pub fn current(self) -> u64 {
        self.0
    }
}
