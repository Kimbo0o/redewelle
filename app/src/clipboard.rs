//! Inhalt der Zwischenablage sichern und wiederherstellen.
//!
//! Unter Linux läuft das über XWayland: GNOME erlaubt Wayland-Programmen den Zugriff nur mit
//! Fokus oder während einer Fernsteuerungs-Sitzung (ADR 0004).

use std::path::PathBuf;

use arboard::{Clipboard, Error, ImageData};

pub enum Saved {
    Files(Vec<PathBuf>),
    Html {
        html: String,
        text: String,
    },
    Text(String),
    Image(ImageData<'static>),
    /// Leer oder in einem Format, das sich nicht sichern lässt.
    Nothing,
}

impl Saved {
    pub fn take(clipboard: &mut Clipboard) -> Self {
        if let Ok(files) = clipboard.get().file_list()
            && !files.is_empty()
        {
            return Self::Files(files);
        }
        if let Ok(text) = clipboard.get_text() {
            return match clipboard.get().html() {
                Ok(html) => Self::Html { html, text },
                Err(_) => Self::Text(text),
            };
        }
        clipboard.get_image().map_or(Self::Nothing, Self::Image)
    }

    pub fn restore(self, clipboard: &mut Clipboard) -> Result<(), Error> {
        match self {
            Self::Files(files) => clipboard.set().file_list(&files),
            Self::Html { html, text } => clipboard.set().html(html, Some(text)),
            Self::Text(text) => clipboard.set_text(text),
            Self::Image(image) => clipboard.set_image(image),
            // Mit leerem Text gehört die Zwischenablage wieder diesem Programm. Ohne Besitzer
            // füllt GNOME sie mit seiner Kopie des diktierten Textes (ADR 0004).
            Self::Nothing if cfg!(target_os = "linux") => clipboard.set_text(""),
            Self::Nothing => clipboard.clear(),
        }
    }

    pub fn kind(&self) -> &'static str {
        match self {
            Self::Files(_) => "Dateien",
            Self::Html { .. } => "Text mit Formatierung",
            Self::Text(_) => "Text",
            Self::Image(_) => "Bild",
            Self::Nothing => "nichts",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Benutzt die echte Zwischenablage und stellt sie danach wieder her.
    #[test]
    #[ignore = "braucht eine grafische Sitzung"]
    fn survives_a_paste() {
        let mut clipboard = Clipboard::new().unwrap();
        let original = Saved::take(&mut clipboard);
        println!("Bisheriger Inhalt: {}", original.kind());
        assert!(!matches!(original, Saved::Nothing), "nicht sicherbar");

        let html = "<b>Grüße</b>";
        clipboard.set().html(html, Some("Grüße")).unwrap();
        let saved = Saved::take(&mut clipboard);
        clipboard.set_text("diktiert").unwrap();
        saved.restore(&mut clipboard).unwrap();
        let text = clipboard.get_text();
        let restored = clipboard.get().html();

        original.restore(&mut clipboard).unwrap();
        assert_eq!(text.unwrap(), "Grüße");
        assert!(restored.unwrap().contains(html));
    }
}
