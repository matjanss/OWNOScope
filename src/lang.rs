//! The interface in other languages. The English text in the code is the key: `tr`
//! gives its translation from the language's file in `assets/lang`, or the English
//! where there is none. Files, remote commands, the report and the log stay English.

use std::cell::Cell;
use std::collections::HashMap;
use std::fmt::Display;
use std::sync::LazyLock;

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Language {
    #[default]
    English,
    German,
    French,
}

impl Language {
    pub const ALL: [Language; 3] = [Language::English, Language::German, Language::French];

    /// Its name in itself, so that it can be found whatever language is shown.
    pub fn label(self) -> &'static str {
        match self {
            Language::English => "English",
            Language::German => "Deutsch",
            Language::French => "Français",
        }
    }

    fn table(self) -> Option<&'static Table> {
        static GERMAN: LazyLock<Table> = LazyLock::new(|| read(include_str!("../assets/lang/de.txt")));
        static FRENCH: LazyLock<Table> = LazyLock::new(|| read(include_str!("../assets/lang/fr.txt")));
        match self {
            Language::English => None,
            Language::German => Some(&GERMAN),
            Language::French => Some(&FRENCH),
        }
    }
}

type Table = HashMap<String, String>;

/// A language file: pairs of lines, the English and its translation, with `\n` for a
/// new line. Empty lines and lines starting with `# ` are skipped.
fn read(file: &str) -> Table {
    let mut lines = file.lines().filter(|l| !l.is_empty() && !l.starts_with("# "));
    let plain = |l: &str| l.replace("\\n", "\n");
    std::iter::from_fn(|| Some((plain(lines.next()?), plain(lines.next()?)))).collect()
}

thread_local! {
    // Of the thread that draws: the others write English.
    static CHOSEN: Cell<Language> = const { Cell::new(Language::English) };
}

/// Show what this thread draws in `language`.
pub fn choose(language: Language) {
    CHOSEN.set(language);
}

/// The text in the chosen language.
pub fn tr(english: &'static str) -> &'static str {
    CHOSEN.get().table().and_then(|t| t.get(english)).map_or(english, String::as_str)
}

/// A translated text with its `{}` places filled in, in order.
pub fn fill(text: &str, with: &[&dyn Display]) -> String {
    let mut parts = text.split("{}");
    let mut out = parts.next().unwrap_or_default().to_string();
    let mut with = with.iter();
    for part in parts {
        if let Some(value) = with.next() {
            out.push_str(&value.to_string());
        }
        out.push_str(part);
    }
    out
}
