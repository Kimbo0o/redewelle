//! Erkennt, wann eine gehaltene Taste losgelassen wurde.
//!
//! GNOME meldet das Loslassen von Shift+F6 nur, wenn F6 vor Shift losgelassen wird. Solange die
//! Taste unten ist, meldet es sie aber regelmäßig neu. Bleibt das aus, gilt sie als losgelassen.

use std::time::{Duration, Instant};

/// So lange dürfen die Wiederholungen ausbleiben (üblich sind 30 ms Abstand).
const SILENCE: Duration = Duration::from_millis(250);

#[derive(Default)]
pub struct Hold {
    held: Option<Held>,
    /// Gemessene Zeit bis zur ersten Wiederholung. Ohne sie lässt sich ein kurzes Antippen
    /// nicht von abgeschalteter Tastenwiederholung unterscheiden.
    first_gap: Option<Duration>,
}

struct Held {
    id: &'static str,
    last: Instant,
    repeating: bool,
}

impl Hold {
    /// Liefert `true`, wenn die Taste neu gedrückt wurde.
    pub fn pressed(&mut self, id: &'static str, now: Instant) -> bool {
        let Some(held) = &mut self.held else {
            self.held = Some(Held {
                id,
                last: now,
                repeating: false,
            });
            return true;
        };
        // Auch die andere Kombination zählt: Ohne Shift wird aus Shift+F6 beim Halten F6.
        if !held.repeating {
            held.repeating = true;
            self.first_gap = Some(now - held.last);
        }
        held.last = now;
        false
    }

    /// Liefert `true`, wenn damit die laufende Aufnahme endet.
    pub fn released(&mut self, id: &str) -> bool {
        self.held.take_if(|held| held.id == id).is_some()
    }

    /// Ab wann die Taste ohne weitere Meldung als losgelassen gilt.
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
        // Vielleicht ist die Wiederholung abgeschaltet, also nicht abbrechen.
        assert_eq!(hold.deadline(), None);
        hold.pressed("shift", start + 500 * MS);
        // Shift losgelassen, F6 noch unten.
        assert!(!hold.pressed("ohne", start + 530 * MS));
        assert_eq!(hold.deadline(), Some(start + 780 * MS));
        hold.expire();
        // Kurzes Antippen: Die Zeit bis zur ersten Wiederholung ist jetzt bekannt.
        let tap = start + 2000 * MS;
        assert!(hold.pressed("shift", tap));
        assert_eq!(hold.deadline(), Some(tap + 750 * MS));
    }
}
