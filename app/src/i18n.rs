//! English and German, for the user interface and for dictation.

use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Language {
    #[serde(rename = "en")]
    English,
    #[serde(rename = "de")]
    German,
}

impl Language {
    pub fn code(self) -> &'static str {
        match self {
            Self::English => "en",
            Self::German => "de",
        }
    }

    /// The first of the user's preferred languages that is available, otherwise English.
    fn pick(preferred: impl IntoIterator<Item = String>) -> Self {
        preferred
            .into_iter()
            .find_map(|locale| {
                let language = locale.split(['-', '_', '.']).next()?;
                match language.to_ascii_lowercase().as_str() {
                    "en" => Some(Self::English),
                    "de" => Some(Self::German),
                    _ => None,
                }
            })
            .unwrap_or(Self::English)
    }
}

/// Language of the user interface. Follows the system language, checked once at startup.
pub fn language() -> Language {
    static LANGUAGE: OnceLock<Language> = OnceLock::new();
    *LANGUAGE.get_or_init(|| Language::pick(sys_locale::get_locales()))
}

/// Text for the user, English first, then German. Both may use `{variables}` like `format!`.
macro_rules! tr {
    ($english:literal, $german:literal $(,)?) => {
        match $crate::i18n::language() {
            $crate::i18n::Language::English => ::std::fmt::format(::std::format_args!($english)),
            $crate::i18n::Language::German => ::std::fmt::format(::std::format_args!($german)),
        }
    };
}
pub(crate) use tr;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_the_first_available_language() {
        let pick = |list: &[&str]| Language::pick(list.iter().map(|s| (*s).to_owned()));
        assert_eq!(pick(&["de-DE", "en-US"]), Language::German);
        assert_eq!(pick(&["en_US.UTF-8", "de"]), Language::English);
        assert_eq!(pick(&["fr-FR", "de-AT", "en"]), Language::German);
        assert_eq!(pick(&["fr-FR"]), Language::English);
        assert_eq!(pick(&["C"]), Language::English);
        assert_eq!(pick(&[]), Language::English);
    }
}
