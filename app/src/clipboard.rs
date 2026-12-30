//! Save and restore the clipboard contents.
//!
//! On Linux this goes through XWayland: GNOME only grants Wayland programs access while they have
//! focus or during a remote desktop session (ADR 0004).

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
    /// Empty or in a format that cannot be saved.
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
            // Empty text makes this program the owner of the clipboard again. Without an owner,
            // GNOME fills it with its own copy of the dictated text (ADR 0004).
            Self::Nothing if cfg!(target_os = "linux") => clipboard.set_text(""),
            Self::Nothing => clipboard.clear(),
        }
    }

    pub fn kind(&self) -> &'static str {
        match self {
            Self::Files(_) => "files",
            Self::Html { .. } => "formatted text",
            Self::Text(_) => "text",
            Self::Image(_) => "image",
            Self::Nothing => "nothing",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Uses the real clipboard and restores it afterwards.
    #[test]
    #[ignore = "needs a graphical session"]
    fn survives_a_paste() {
        let mut clipboard = Clipboard::new().unwrap();
        let original = Saved::take(&mut clipboard);
        println!("Previous contents: {}", original.kind());
        assert!(!matches!(original, Saved::Nothing), "cannot be saved");

        let html = "<b>Grüße</b>";
        clipboard.set().html(html, Some("Grüße")).unwrap();
        let saved = Saved::take(&mut clipboard);
        clipboard.set_text("dictated").unwrap();
        saved.restore(&mut clipboard).unwrap();
        let text = clipboard.get_text();
        let restored = clipboard.get().html();

        original.restore(&mut clipboard).unwrap();
        assert_eq!(text.unwrap(), "Grüße");
        assert!(restored.unwrap().contains(html));
    }
}
