//! What was opened to answer a size query, kept for the load that follows. The values are handed
//! back to be dropped, so that a caller can do that after unlocking.

use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

const KEEP: Duration = Duration::from_secs(2);
/// Each value holds one of the game's open files.
const LIMIT: usize = 8;

pub struct Kept<T>(Vec<(PathBuf, Instant, T)>);

impl<T> Default for Kept<T> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

impl<T> Kept<T> {
    /// Removes what was opened too long ago.
    #[must_use]
    pub fn expire(&mut self, now: Instant) -> Vec<T> {
        self.0
            .extract_if(.., |e| now.saturating_duration_since(e.1) > KEEP)
            .map(|e| e.2)
            .collect()
    }

    /// The value for `path` and when it was opened.
    pub fn take(&mut self, path: &Path) -> Option<(T, Instant)> {
        let at = self.0.iter().position(|e| e.0 == path)?;
        let (_, since, value) = self.0.remove(at);
        Some((value, since))
    }

    /// Keeps `value`. Returns what there is no room for.
    #[must_use]
    pub fn add(&mut self, path: PathBuf, value: T, since: Instant) -> Option<T> {
        if self.0.iter().any(|e| e.0 == path) {
            return Some(value);
        }
        self.0.push((path, since, value));
        (self.0.len() > LIMIT).then(|| self.0.remove(0).2)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn add_take_expire_limit() {
        let start = Instant::now();
        let mut kept = Kept::default();
        let path = |n: usize| PathBuf::from(n.to_string());
        assert_eq!(kept.add(path(0), 0, start), None);
        assert_eq!(kept.add(path(0), 100, start), Some(100));
        assert_eq!(kept.take(&path(0)), Some((0, start)));
        assert_eq!(kept.take(&path(0)), None);
        for n in 0..LIMIT {
            assert_eq!(kept.add(path(n), n, start), None);
        }
        assert_eq!(kept.add(path(LIMIT), LIMIT, start + KEEP), Some(0));
        assert!(kept.expire(start + KEEP).is_empty());
        let old = kept.expire(start + KEEP + Duration::from_millis(1));
        assert_eq!(old, (1..LIMIT).collect::<Vec<_>>());
        assert_eq!(kept.take(&path(LIMIT)), Some((LIMIT, start + KEEP)));
    }
}
