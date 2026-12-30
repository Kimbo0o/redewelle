//! Detects when a held key has been released.
//!
//! GNOME only reports the release of Shift+F6 if F6 is released before Shift. But while the key is
//! down, GNOME keeps reporting it. Once that stops, the key counts as released.

use std::time::{Duration, Instant};

/// How long the repeats may stay away (usually they come every 30 ms).
const SILENCE: Duration = Duration::from_millis(250);

#[derive(Default)]
pub struct Hold {
    held: Option<Held>,
    /// Measured time until the first repeat. Without it, a short tap cannot be told apart from
    /// disabled key repeat.
    first_gap: Option<Duration>,
}

struct Held {
    id: &'static str,
    last: Instant,
    repeating: bool,
}

impl Hold {
    /// Returns `true` if the key was newly pressed.
    pub fn pressed(&mut self, id: &'static str, now: Instant) -> bool {
        let Some(held) = &mut self.held else {
            self.held = Some(Held {
                id,
                last: now,
                repeating: false,
            });
            return true;
        };
        // The other combination counts too: without Shift, a held Shift+F6 turns into F6.
        if !held.repeating {
            held.repeating = true;
            self.first_gap = Some(now - held.last);
        }
        held.last = now;
        false
    }

    /// Returns `true` if this ends the running recording.
    pub fn released(&mut self, id: &str) -> bool {
        self.held.take_if(|held| held.id == id).is_some()
    }

    /// When the key counts as released if nothing more is reported.
    pub fn deadline(&self) -> Option<Instant> {
        let held = self.held.as_ref()?;
        let gap = if held.repeating {
            Duration::ZERO
        } else {
            self.first_gap?
        };
        Some(held.last + gap + SILENCE)
    }

    pub fn expire(&mut self) {
        self.held = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: Duration = Duration::from_millis(1);

    #[test]
    fn normal_release_ends_the_hold() {
        let (mut hold, start) = (Hold::default(), Instant::now());
        assert!(hold.pressed("a", start));
        assert!(!hold.pressed("a", start + 500 * MS));
        assert!(!hold.released("b"));
        assert!(hold.released("a"));
        assert!(!hold.released("a"));
        assert_eq!(hold.deadline(), None);
    }

    #[test]
    fn missing_repeats_end_the_hold() {
        let (mut hold, start) = (Hold::default(), Instant::now());
        hold.pressed("shift", start);
        // Key repeat may be disabled, so do not stop.
        assert_eq!(hold.deadline(), None);
        hold.pressed("shift", start + 500 * MS);
        // Shift released, F6 still down.
        assert!(!hold.pressed("plain", start + 530 * MS));
        assert_eq!(hold.deadline(), Some(start + 780 * MS));
        hold.expire();
        // Short tap: the time until the first repeat is known by now.
        let tap = start + 2000 * MS;
        assert!(hold.pressed("shift", tap));
        assert_eq!(hold.deadline(), Some(tap + 750 * MS));
    }
}
