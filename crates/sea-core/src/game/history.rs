//! The probe's bookkeeping: it numbers each change of the match record (a "generation") and lists
//! the files the game loads right after one, within limits. Log only.
#![forbid(unsafe_code)]

use super::match_info::Snapshot;

/// Files listed per generation.
const WINDOW: u32 = 3_000;
/// Files listed in one session.
const LIMIT: u32 = 60_000;

#[derive(Default)]
pub struct History {
    last: Option<Snapshot>,
    generation: u64,
    remaining: u32,
    total: u32,
}

/// The place of one loaded file in the listing.
#[derive(Debug, PartialEq, Eq)]
pub struct FileSlot {
    pub generation: u64,
    /// Counted from 1 within the generation.
    pub n: u32,
    /// Counted from 1 within the session.
    pub total: u32,
    /// This is the last file the session lists.
    pub at_limit: bool,
}

impl History {
    /// The generation to log this record under, `None` if there is nothing new to log. `before`
    /// is the record before the game function ran, where the caller has it.
    pub fn record(&mut self, before: Option<Snapshot>, after: Snapshot) -> Option<u64> {
        if self.last != Some(after) || before.is_some_and(|s| s != after) {
            self.last = Some(after);
            self.generation += 1;
            self.remaining = WINDOW;
        } else if before.is_none() {
            return None;
        }
        Some(self.generation)
    }

    /// Counts a loaded file, `None` if it is not to be listed.
    pub fn file(&mut self) -> Option<FileSlot> {
        if self.remaining == 0 || self.total == LIMIT {
            return None;
        }
        self.total += 1;
        self.remaining -= 1;
        Some(FileSlot {
            generation: self.generation,
            n: WINDOW - self.remaining,
            total: self.total,
            at_limit: self.total == LIMIT,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slot(generation: u64, n: u32, total: u32, at_limit: bool) -> Option<FileSlot> {
        Some(FileSlot {
            generation,
            n,
            total,
            at_limit,
        })
    }

    #[test]
    fn changes_and_file_limits() {
        let mut history = History::default();
        let a = Snapshot::default();
        let b = Snapshot { stadium: 29, ..a };
        assert_eq!(history.file(), None);
        assert_eq!(history.record(None, a), Some(1));
        assert_eq!(history.record(None, a), None);
        assert_eq!(history.file(), slot(1, 1, 1, false));
        assert_eq!(history.record(Some(a), a), Some(1));
        assert_eq!(history.file(), slot(1, 2, 2, false));
        assert_eq!(history.record(None, b), Some(2));
        for n in 1..=WINDOW {
            assert_eq!(history.file(), slot(2, n, n + 2, false));
        }
        assert_eq!(history.file(), None);
        assert_eq!(history.record(Some(a), b), Some(3));
        history.total = LIMIT - 1;
        assert_eq!(history.file(), slot(3, 1, LIMIT, true));
        assert_eq!(history.record(None, a), Some(4));
        assert_eq!(history.file(), None);
    }
}
