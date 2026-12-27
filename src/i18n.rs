//! The language of what Kai shows (`ui.language`): English, the language the code is written in,
//! German, French or Spanish.
//!
//! A text is named by its English wording: [`tr`] hands back the German one while German is
//! chosen and the English one otherwise, also for a text the catalog does not have, so a text
//! nobody translated yet is shown in English rather than not at all. [`trf`] fills a text's `{}`
//! places in order. What is said to a model or written to the log stays English whatever the
//! setting: tool descriptions, a call's refusal, every log line.
//!
//! Texts built at run time (notifications, the tray's tooltip) go through [`tr_text`], which also
//! knows a wording with places (`"voice stopped: {}"`) and looks up what fills them; what the
//! catalog does not know, such as a server's or the system's own words, stays as it is.
//!
//! Translated: the tray's menu and tooltip, the notifications, the tool confirmation, the pairing
//! dialogs and the configuration window's title. The configuration window's page has its own
//! catalog (`ui/src/i18n.rs`), since it is its own crate.
//!
//! The wordings are in a gettext catalog per language, `i18n/kai/<code>.po` (its English wording
//! is the msgid), built into Kai and read once ([`catalog`], `i18n/po.rs`).
//!
//! The choice is the process's: the core sets it at start and when the setting changes
//! (`Core::take_config`), and every surface reads it when it builds its text.

use std::sync::atomic::{AtomicU8, Ordering};

use serde::{Deserialize, Serialize};

/// `ui.language`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    #[default]
    En,
    De,
    Fr,
    Es,
}

/// `[ui]`: how Kai's own surfaces read.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct UiConfig {
    pub language: Language,
}

/// The key, for the configuration operations' effect (it applies at once).
pub const LANGUAGE_KEY: &str = "ui.language";

static CURRENT: AtomicU8 = AtomicU8::new(0);

pub fn set(language: Language) {
    CURRENT.store(language as u8, Ordering::Relaxed);
}

pub fn current() -> Language {
    let now = CURRENT.load(Ordering::Relaxed);
    [Language::De, Language::Fr, Language::Es]
        .into_iter()
        .find(|l| *l as u8 == now)
        .unwrap_or(Language::En)
}

/// `english` in the chosen language.
pub fn tr(english: &str) -> &str {
    tr_in(current(), english)
}

/// `english` in `language`; the English wording where the catalog has none.
pub fn tr_in(language: Language, english: &str) -> &str {
    catalog(language)
        .iter()
        .find(|(en, _)| en == english)
        .map_or(english, |(_, said)| said.as_str())
}

/// [`tr`] of a text with `{}` places, filled with `args` in order.
pub fn trf(english: &str, args: &[&str]) -> String {
    fill(tr(english), args)
}

/// `text` in the chosen language, for a text built at run time (a notification, a tooltip line):
/// a catalog wording as it is, or one made from a wording with places (`"voice stopped: {};
/// press the talk key to start again"`), whose filled parts are looked up the same way. What the
/// catalog does not know, such as a server's or the system's own words, stays as it is.
pub fn tr_text(text: &str) -> String {
    match current() {
        Language::En => text.to_owned(),
        language => translate(language, text, 0),
    }
}

/// [`tr_text`] in `language`; `depth` bounds the parts within parts.
fn translate(language: Language, text: &str, depth: u8) -> String {
    let catalog = catalog(language);
    if let Some((_, said)) = catalog.iter().find(|(en, _)| en == text) {
        return said.clone();
    }
    if depth >= 4 {
        return text.to_owned();
    }
    // The wording that says most in its own words wins: "voice stopped: {}" before "{}: {}".
    let mut best: Option<(usize, &str, Vec<&str>)> = None;
    for (en, de) in catalog {
        if !en.contains("{}") {
            continue;
        }
        let said = en.len() - 2 * en.matches("{}").count();
        if said < 6 || best.as_ref().is_some_and(|(b, _, _)| *b >= said) {
            continue;
        }
        if let Some(parts) = parts_of(en, text) {
            best = Some((said, de.as_str(), parts));
        }
    }
    match best {
        Some((_, de, parts)) => {
            let parts: Vec<String> = parts
                .iter()
                .map(|p| translate(language, p, depth + 1))
                .collect();
            fill(de, &parts.iter().map(String::as_str).collect::<Vec<_>>())
        }
        None => text.to_owned(),
    }
}

#[path = "../i18n/po.rs"]
pub(crate) mod po;

/// A catalog's entries: (English, the language's), as [`po::parse`] reads them.
type Entries = Vec<(String, String)>;

/// Each language's catalog file (`i18n/kai/<code>.po`), built into Kai. A language is added here,
/// in [`Language`] and in the page's list (`ui/src/i18n.rs`).
const CATALOGS: [(Language, &str); 3] = [
    (Language::De, include_str!("../i18n/kai/de.po")),
    (Language::Fr, include_str!("../i18n/kai/fr.po")),
    (Language::Es, include_str!("../i18n/kai/es.po")),
];

/// `language`'s wordings by their English ones (English: none, a text is its own wording), read
/// from its file once. A file that does not read is logged and leaves the language English; the
/// tests read every file, so a build never ships one.
fn catalog(language: Language) -> &'static [(String, String)] {
    static READ: std::sync::OnceLock<Vec<(Language, Entries)>> = std::sync::OnceLock::new();
    let read = READ.get_or_init(|| {
        CATALOGS
            .iter()
            .map(|(l, text)| {
                let entries = po::parse(text).unwrap_or_else(|e| {
                    tracing::error!("the {l:?} catalog does not read: {e}; it stays English");
                    Vec::new()
                });
                (*l, entries)
            })
            .collect()
    });
    read.iter()
        .find(|(l, _)| *l == language)
        .map_or(&[], |(_, entries)| entries.as_slice())
}

/// The parts of `text` that fill `wording`'s places, if `text` is `wording` filled: each place
/// takes the shortest part after which the wording's next words follow, the last one the rest; a
/// part may be empty (an update's notes when it has none).
fn parts_of<'a>(wording: &str, text: &'a str) -> Option<Vec<&'a str>> {
    let words: Vec<&str> = wording.split("{}").collect();
    let mut rest = text.strip_prefix(words[0])?;
    let mut parts = Vec::new();
    for (i, next) in words.iter().enumerate().skip(1) {
        let at = if i == words.len() - 1 {
            if !rest.ends_with(next) {
                return None;
            }
            rest.len() - next.len()
        } else {
            rest.find(next)?
        };
        parts.push(&rest[..at]);
        rest = &rest[at + next.len()..];
    }
    Some(parts)
}

/// `text` with its `{}` places filled in order; a place without an argument stays.
pub fn fill(text: &str, args: &[&str]) -> String {
    let mut out = String::with_capacity(text.len());
    let mut args = args.iter();
    let mut rest = text;
    while let Some(at) = rest.find("{}") {
        out.push_str(&rest[..at]);
        match args.next() {
            Some(a) => out.push_str(a),
            None => out.push_str("{}"),
        }
        rest = &rest[at + 2..];
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// English is the wording itself; German is the catalog's, and the English one where the
    /// catalog has none.
    #[test]
    fn a_text_reads_in_the_language_asked_for() {
        assert_eq!(tr_in(Language::En, "Quit"), "Quit");
        assert_eq!(tr_in(Language::De, "Quit"), "Beenden");
        assert_eq!(
            tr_in(Language::De, "a text nobody translated"),
            "a text nobody translated"
        );
        assert_eq!(Language::default(), Language::En);
    }

    #[test]
    fn places_are_filled_in_order() {
        assert_eq!(fill("Run {}", &["tidy"]), "Run tidy");
        assert_eq!(
            fill(
                tr_in(Language::De, "Let {} run {}?"),
                &["Kai selbst", "kai__open"]
            ),
            "Darf Kai selbst das Werkzeug kai__open ausführen?"
        );
        assert_eq!(
            fill("{} and {}", &["a"]),
            "a and {}",
            "a place too many stays"
        );
        assert_eq!(fill("none", &["a"]), "none");
    }

    /// A text built at run time: a wording with places is found, and what fills them is looked
    /// up too; a part nobody translated (a server's words) stays; the wording that says most in
    /// its own words wins; English is the text itself.
    #[test]
    fn a_built_text_is_translated_with_its_parts() {
        let de = |t: &str| translate(Language::De, t, 0);
        assert_eq!(
            de("voice stopped: lmgw went away (close 1006); press the talk key to start again"),
            "Sprache gestoppt: lmgw ist weg (close 1006); drück die Sprechtaste, um neu zu starten"
        );
        assert_eq!(
            de(
                "no speech for 300 s (voice.conversation_timeout_s); Kai keeps listening (automatic mode)"
            ),
            "300 s keine Sprache (voice.conversation_timeout_s); Kai hört weiter zu (automatischer Modus)"
        );
        assert_eq!(
            de("voice could not start: the gateway said no"),
            "Sprache konnte nicht starten: the gateway said no"
        );
        assert_eq!(de("something Kai never says"), "something Kai never says");
        // An update without notes leaves its place empty.
        assert_eq!(
            de(
                "Kai 0.2.0 is available (you have 0.1.0).\n\nInstall downloads it and asks for your password to install the package."
            ),
            "Kai 0.2.0 ist verfügbar (du hast 0.1.0).\n\n„Installieren“ lädt es herunter und fragt nach deinem Passwort, um das Paket zu installieren."
        );
        assert_eq!(fill("x", &[]), "x");
    }

    /// French and Spanish read from their files like German, built texts too, and `ui.language`
    /// names them by their codes.
    #[test]
    fn french_and_spanish_are_there() {
        assert_eq!(tr_in(Language::Fr, "Quit"), "Quitter");
        assert_eq!(tr_in(Language::Es, "Quit"), "Salir");
        assert_eq!(
            translate(
                Language::Fr,
                "voice could not start: the gateway said no",
                0
            ),
            "la voix n'a pas pu démarrer : the gateway said no"
        );
        assert_eq!(
            translate(Language::Es, "Kai 0.2.0 is the latest version.", 0),
            "Kai 0.2.0 es la última versión."
        );
        let words: Vec<String> = [Language::En, Language::De, Language::Fr, Language::Es]
            .iter()
            .map(|l| serde_json::to_string(l).unwrap())
            .collect();
        assert_eq!(words, ["\"en\"", "\"de\"", "\"fr\"", "\"es\""]);
    }

    /// The texts other modules build their notifications and tooltip lines from are in the
    /// catalog word for word: a reworded constant fails here, not by staying English.
    #[test]
    fn the_constants_notifications_are_built_from_are_known() {
        for english in [
            crate::tray::model::DISABLED,
            crate::tray::model::EXPIRED,
            crate::instance::WAITING,
        ] {
            assert_ne!(tr_in(Language::De, english), english, "{english}");
        }
        let disabled = format!(
            "{}; then the tray's \"Try again\"",
            crate::tray::model::DISABLED
        );
        assert!(
            translate(Language::De, &disabled, 0)
                .starts_with("dieses Gerät wurde in lmgw deaktiviert"),
            "{disabled}"
        );
    }

    /// Every catalog file reads; a wording keeps its English one's places, no English wording is
    /// there twice, and every language has every wording German has (German is the complete one:
    /// a text added in German and missing in another language fails here, not by showing English).
    #[test]
    fn the_catalogs_are_consistent_and_complete() {
        let german: Vec<&str> = catalog(Language::De)
            .iter()
            .map(|(en, _)| en.as_str())
            .collect();
        assert!(german.len() > 200, "{}", german.len());
        for (language, text) in CATALOGS {
            let entries = po::parse(text).unwrap_or_else(|e| panic!("{language:?}: {e}"));
            for (i, (en, said)) in entries.iter().enumerate() {
                assert_eq!(
                    en.matches("{}").count(),
                    said.matches("{}").count(),
                    "{language:?}: {en}: the places differ"
                );
                assert!(
                    entries[..i].iter().all(|(other, _)| other != en),
                    "{language:?}: {en} is there twice"
                );
            }
            for en in &german {
                assert!(
                    entries.iter().any(|(e, _)| e == en),
                    "{language:?} lacks: {en}"
                );
            }
        }
    }
}
