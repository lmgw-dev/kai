//! A gettext catalog (`.po`), as Kai's two catalogs read it: Kai's own (`i18n/kai/<lang>.po`,
//! `src/i18n.rs`) and the configuration window's page (`i18n/page/<lang>.po`, `ui/src/i18n.rs`,
//! which includes this file by its path, being its own crate).
//!
//! The part of the format they use: `msgid` (the English wording, as the code writes it) and
//! `msgstr` (the language's), each a quoted string that may go on in quoted lines below it, with
//! the escapes `\n`, `\t`, `\"` and `\\`; `#` lines are comments. The header (the empty `msgid`)
//! and an entry nobody translated yet (an empty `msgstr`) are left out, so its English shows.
//! Anything else (`msgctxt`, plurals) is refused, so a catalog never means more than Kai reads.

/// The translated entries of `text`, in its order: (English, translation).
pub fn parse(text: &str) -> Result<Vec<(String, String)>, String> {
    let mut entries = Vec::new();
    let mut id: Option<String> = None;
    let mut msg: Option<String> = None;
    let mut done = |id: &mut Option<String>, msg: &mut Option<String>, line: usize| match (
        id.take(),
        msg.take(),
    ) {
        (None, None) => Ok(()),
        (Some(i), Some(m)) => {
            if !i.is_empty() && !m.is_empty() {
                entries.push((i, m));
            }
            Ok(())
        }
        _ => Err(format!("line {line}: a msgid without its msgstr")),
    };
    for (n, raw) in text.lines().enumerate() {
        let line = raw.trim();
        let n = n + 1;
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(rest) = line.strip_prefix("msgid ") {
            done(&mut id, &mut msg, n)?;
            id = Some(quoted(rest, n)?);
        } else if let Some(rest) = line.strip_prefix("msgstr ") {
            if id.is_none() || msg.is_some() {
                return Err(format!("line {n}: a msgstr without its msgid"));
            }
            msg = Some(quoted(rest, n)?);
        } else if line.starts_with('"') {
            let more = quoted(line, n)?;
            match (&mut id, &mut msg) {
                (_, Some(m)) => m.push_str(&more),
                (Some(i), None) => i.push_str(&more),
                _ => return Err(format!("line {n}: a string outside an entry")),
            }
        } else {
            return Err(format!(
                "line {n}: Kai's catalogs read msgid and msgstr only: {line}"
            ));
        }
    }
    done(&mut id, &mut msg, text.lines().count())?;
    Ok(entries)
}

/// The text of one quoted string (`"…"`), its escapes resolved.
fn quoted(s: &str, line: usize) -> Result<String, String> {
    let inner = s
        .strip_prefix('"')
        .and_then(|r| r.strip_suffix('"'))
        .filter(|_| s.len() >= 2)
        .ok_or_else(|| format!("line {line}: not a quoted string: {s}"))?;
    let mut out = String::with_capacity(inner.len());
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => match chars.next() {
                Some('n') => out.push('\n'),
                Some('t') => out.push('\t'),
                Some('"') => out.push('"'),
                Some('\\') => out.push('\\'),
                other => return Err(format!("line {line}: an unknown escape \\{other:?}")),
            },
            '"' => return Err(format!("line {line}: a quote inside a string must be \\\"")),
            c => out.push(c),
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::parse;

    #[test]
    fn a_catalog_reads_its_entries_and_skips_the_header_and_the_untranslated() {
        let text = "# a comment\nmsgid \"\"\nmsgstr \"\"\n\"Content-Type: text/plain; charset=UTF-8\\n\"\n\n\
                    #. The tray's menu.\nmsgid \"Quit\"\nmsgstr \"Beenden\"\n\n\
                    msgid \"\"\n\"a\\n\"\n\"b \\\"c\\\"\"\nmsgstr \"x\\ty\"\n\n\
                    msgid \"Not yet\"\nmsgstr \"\"\n";
        assert_eq!(
            parse(text).unwrap(),
            vec![
                ("Quit".to_owned(), "Beenden".to_owned()),
                ("a\nb \"c\"".to_owned(), "x\ty".to_owned()),
            ]
        );
    }

    #[test]
    fn what_kai_does_not_read_is_refused() {
        assert!(parse("msgctxt \"menu\"\nmsgid \"Quit\"\nmsgstr \"Beenden\"\n").is_err());
        assert!(parse("msgid \"Quit\"\n").is_err());
        assert!(parse("msgstr \"Beenden\"\n").is_err());
        assert!(parse("msgid \"a\\q\"\nmsgstr \"b\"\n").is_err());
        assert!(parse("msgid \"a\"b\"\nmsgstr \"c\"\n").is_err());
    }
}
