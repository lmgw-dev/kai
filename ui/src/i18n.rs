//! The page's language (`ui.language`, the Settings page's first setting): English, the language
//! the page is written in, German, French or Spanish.
//!
//! A text is named by its English wording: [`t`] hands back the German one while German is chosen,
//! and the English one otherwise, also for a text this catalog does not have. The page is built
//! again when the setting changes (`app::App`), so a text is read once, when it is shown. Kai's
//! other surfaces have their own catalog (`src/i18n.rs`); lmgw's profile editor on the Personality
//! page is lmgw's and stays English. The wordings are in a gettext catalog per language,
//! `i18n/page/<code>.po` (its English wording is the msgid), built in and read once.

use std::sync::atomic::{AtomicUsize, Ordering};

#[path = "../../i18n/po.rs"]
mod po;

/// Each language's catalog file (`i18n/page/<code>.po`) by its `ui.language` word, built into the
/// page. A language is added here, in Kai's list (`src/i18n.rs`) and as a choice of the setting.
const CATALOGS: [(&str, &str); 3] = [
    ("de", include_str!("../../i18n/page/de.po")),
    ("fr", include_str!("../../i18n/page/fr.po")),
    ("es", include_str!("../../i18n/page/es.po")),
];

/// The chosen language: its place in [`CATALOGS`] plus one, `0` for English.
static CHOSEN: AtomicUsize = AtomicUsize::new(0);

/// `ui.language`'s word: one of [`CATALOGS`], anything else English.
pub fn set(word: &str) {
    let at = CATALOGS.iter().position(|(code, _)| *code == word);
    CHOSEN.store(at.map_or(0, |i| i + 1), Ordering::Relaxed);
}

/// `english` in the chosen language.
pub fn t(english: &'static str) -> &'static str {
    match CHOSEN.load(Ordering::Relaxed) {
        0 => english,
        n => lookup(CATALOGS[n - 1].0, english).unwrap_or(english),
    }
}

/// `language`'s catalog, read from its file once; a file that does not read leaves the language
/// English (the tests read every file, so a build never ships one).
fn catalog(language: &str) -> &'static [(String, String)] {
    static READ: std::sync::OnceLock<Vec<Vec<(String, String)>>> = std::sync::OnceLock::new();
    let read = READ.get_or_init(|| {
        CATALOGS
            .iter()
            .map(|(_, text)| po::parse(text).unwrap_or_default())
            .collect()
    });
    CATALOGS
        .iter()
        .position(|(code, _)| *code == language)
        .map_or(&[], |i| read[i].as_slice())
}

/// `english` in `language`, if its catalog has it.
pub(crate) fn lookup(language: &str, english: &str) -> Option<&'static str> {
    catalog(language)
        .iter()
        .find(|(en, _)| en == english)
        .map(|(_, said)| said.as_str())
}

/// [`t`] of a text known only at run time (a word or a line of Kai's settings catalog). A text
/// the catalog lacks as it is may be one it has with a place filled (`Routine {}` for a routine's
/// name): the place keeps what was in it.
pub fn tr(english: &str) -> String {
    match CHOSEN.load(Ordering::Relaxed) {
        0 => english.to_owned(),
        n => translate(CATALOGS[n - 1].0, english),
    }
}

/// [`tr`] in `language`.
fn translate(language: &str, english: &str) -> String {
    if let Some(said) = lookup(language, english) {
        return said.to_owned();
    }
    catalog(language)
        .iter()
        .filter(|(en, _)| en != "{}" && en.matches("{}").count() == 1)
        .find_map(|(en, said)| {
            let (before, after) = en.split_once("{}")?;
            let filled = english.strip_prefix(before)?.strip_suffix(after)?;
            (!filled.is_empty()).then(|| said.replacen("{}", filled, 1))
        })
        .unwrap_or_else(|| english.to_owned())
}

/// [`t`] of a text with `{}` places, filled with `args` in order.
pub fn tf(english: &'static str, args: &[&str]) -> String {
    let mut out = String::new();
    let mut args = args.iter();
    let mut rest = t(english);
    while let Some(at) = rest.find("{}") {
        out.push_str(&rest[..at]);
        out.push_str(args.next().copied().unwrap_or("{}"));
        rest = &rest[at + 2..];
    }
    out.push_str(rest);
    out
}

/// The German wording of `english`, if the catalog has one.
pub fn german(english: &str) -> Option<&'static str> {
    lookup("de", english)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every catalog file reads; a wording keeps its English one's places, no English wording is
    /// there twice, and every language has every wording German has (German is the complete one).
    #[test]
    fn the_catalogs_are_consistent_and_complete() {
        let german: Vec<&str> = catalog("de").iter().map(|(en, _)| en.as_str()).collect();
        assert!(german.len() > 200, "{}", german.len());
        for (language, text) in CATALOGS {
            let entries = po::parse(text).unwrap_or_else(|e| panic!("{language}: {e}"));
            for (i, (en, said)) in entries.iter().enumerate() {
                assert_eq!(
                    en.matches("{}").count(),
                    said.matches("{}").count(),
                    "{language}: {en}: the places differ"
                );
                assert!(
                    entries[..i].iter().all(|(other, _)| other != en),
                    "{language}: {en} is there twice"
                );
            }
            for en in &german {
                assert!(
                    entries.iter().any(|(e, _)| e == en),
                    "{language} lacks: {en}"
                );
            }
        }
    }

    /// A text with its place filled is found by its catalog wording; one that matches none stays.
    #[test]
    fn a_filled_text_is_translated_by_its_pattern() {
        assert_eq!(translate("es", "Routine backup"), "Rutina backup");
        assert_eq!(translate("de", "Advanced (3)"), "Erweitert (3)");
        assert_eq!(translate("de", "home"), "home");
        assert_eq!(translate("fr", "Language"), "Langue");
    }

    #[test]
    fn every_tool_and_group_is_translated() {
        for (area, name, line) in crate::wire::TOOL_AREAS {
            assert!(german(name).is_some(), "{area}: {name}");
            assert!(german(line).is_some(), "{area}: {line}");
        }
        for (tool, name, line) in crate::wire::TOOLS {
            assert!(german(name).is_some(), "{tool}: {name}");
            assert!(german(line).is_some(), "{tool}: {line}");
        }
    }

    #[test]
    fn every_capability_is_translated() {
        for (cap, name, line) in crate::wire::CAPABILITIES {
            assert!(german(name).is_some(), "{cap}: {name}");
            assert!(german(line).is_some(), "{cap}: {line}");
        }
    }

    #[test]
    fn a_text_without_a_german_wording_stays_english() {
        assert_eq!(german("Stay"), Some("Bleiben"));
        assert_eq!(german("a text nobody translated"), None);
        // English is chosen unless the page set German: the wording itself.
        assert_eq!(t("Stay"), "Stay");
        assert_eq!(tf("Default ({})", &["confirm"]), "Default (confirm)");
    }
}
