//! The texts of StremioWT. The French text is the key; a missing one falls back to English, then French.

use std::collections::HashMap;
use std::sync::LazyLock;

mod extra;
#[rustfmt::skip]
mod table;

/// Code and own name of every language, in the order to show them.
pub use table::LANGUAGES;

type Row = [&'static str; LANGUAGES.len()];

const ENGLISH: usize = 1;

fn rows() -> impl Iterator<Item = &'static Row> {
    table::TABLE.iter().chain(extra::EXTRA)
}

static BY_FRENCH: LazyLock<HashMap<&str, &Row>> =
    LazyLock::new(|| rows().map(|row| (row[0], row)).collect());

fn column(lang: &str) -> Option<usize> {
    LANGUAGES.iter().position(|(code, _)| *code == lang)
}

fn pick(row: &Row, column: usize) -> &'static str {
    [row[column], row[ENGLISH]]
        .into_iter()
        .find(|text| !text.is_empty())
        .unwrap_or(row[0])
}

/// Whether there are texts for this two-letter code.
pub fn supported(lang: &str) -> bool {
    column(lang).is_some()
}

/// The language of the system if there are texts for it, else English.
pub fn system_lang() -> &'static str {
    system_column(|name| std::env::var_os(name).map(|v| v.to_string_lossy().into_owned()))
        .map_or(LANGUAGES[ENGLISH].0, |i| LANGUAGES[i].0)
}

/// What .NET does on Linux: the first variable that is set decides, even an empty one, and `LANGUAGE` does not count.
fn system_column(env: impl Fn(&str) -> Option<String>) -> Option<usize> {
    let locale = ["LC_ALL", "LC_MESSAGES", "LANG"]
        .into_iter()
        .find_map(env)?;
    let lang = locale.split(['_', '-', '.', '@']).next()?;
    column(&lang.to_ascii_lowercase())
}

/// Texts in one language. Cheap to clone.
#[derive(Clone, Debug)]
pub struct Texts {
    column: usize,
}

impl Texts {
    /// `lang` is a two-letter code; an unknown one gives English.
    pub fn new(lang: &str) -> Self {
        Self {
            column: column(lang).unwrap_or(ENGLISH),
        }
    }

    /// The language the user chose, if there are texts for it, else the system's.
    pub fn for_user(chosen: Option<&str>) -> Self {
        match chosen {
            Some(lang) if supported(lang) => Self::new(lang),
            _ => Self::new(system_lang()),
        }
    }

    pub fn lang(&self) -> &str {
        LANGUAGES[self.column].0
    }

    /// Arabic is laid out from right to left, or Latin words land in the wrong place in a sentence.
    pub fn is_right_to_left(&self) -> bool {
        self.lang() == "ar"
    }

    pub fn t(&self, fr: &str) -> String {
        match BY_FRENCH.get(fr) {
            Some(row) => pick(row, self.column).to_owned(),
            None => fr.to_owned(),
        }
    }

    /// Like `string.Format`: `{0}`, `{1}`… are replaced by `args`, `{{` and `}}` are braces. Where .NET would throw, the
    /// text stays as it is. Widths and formats (`{0,5}`, `{0:x}`) are not read: no text has any.
    pub fn f(&self, fr: &str, args: &[&str]) -> String {
        let text = self.t(fr);
        format(&text, args).unwrap_or(text)
    }

    /// French text → text in this language, for `__WT_I18N__` in the page's script.
    pub fn for_page(&self) -> Vec<(&'static str, &'static str)> {
        rows().map(|row| (row[0], pick(row, self.column))).collect()
    }
}

fn format(text: &str, args: &[&str]) -> Option<String> {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(['{', '}']) {
        out.push_str(&rest[..at]);
        let (brace, after) = rest[at..].split_at(1);
        if let Some(after) = after.strip_prefix(brace) {
            out.push_str(brace);
            rest = after;
            continue;
        }
        if brace == "}" {
            return None;
        }
        let (item, after) = after.split_once('}')?;
        let index = item.trim_end_matches(' ');
        if !index.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        out.push_str(args.get(index.parse::<usize>().ok()?)?);
        rest = after;
    }
    out.push_str(rest);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every `{n}`, in order of number. Fails on a brace that is anything else.
    fn slots(text: &str) -> Vec<usize> {
        let mut found: Vec<usize> = text
            .split('{')
            .skip(1)
            .map(|part| {
                let (index, _) = part.split_once('}').expect(text);
                index.parse().expect(text)
            })
            .collect();
        assert_eq!(text.matches('}').count(), found.len(), "{text}");
        found.sort_unstable();
        found
    }

    #[test]
    fn the_original_texts_are_complete() {
        assert_eq!(LANGUAGES.len(), 15);
        assert_eq!(table::TABLE.len(), 341);
        for row in &table::TABLE {
            for (text, (lang, _)) in row.iter().zip(LANGUAGES) {
                assert!(!text.is_empty(), "no {lang} for {:?}", row[0]);
            }
        }
    }

    #[test]
    fn added_texts_have_english() {
        for row in extra::EXTRA {
            assert!(
                !row[0].is_empty() && !row[ENGLISH].is_empty(),
                "{:?}",
                row[0]
            );
        }
    }

    #[test]
    fn no_key_is_there_twice() {
        assert_eq!(BY_FRENCH.len(), rows().count());
    }

    #[test]
    fn translations_take_the_same_arguments() {
        for row in rows() {
            for (text, (lang, _)) in row.iter().zip(LANGUAGES) {
                if !text.is_empty() {
                    assert_eq!(slots(text), slots(row[0]), "{lang}: {text}");
                }
            }
        }
    }

    #[test]
    fn a_missing_text_is_english_then_french() {
        let mut row: Row = [""; 15];
        row[0] = "fr";
        assert_eq!(pick(&row, 4), "fr");
        row[ENGLISH] = "en";
        assert_eq!(pick(&row, 4), "en");
        row[4] = "zh";
        assert_eq!(pick(&row, 4), "zh");
        assert_eq!(pick(&row, 0), "fr");
    }

    #[test]
    fn system_language_as_dotnet_picks_it() {
        let golden = include_str!("../tests/golden/dotnet.tsv");
        let mut seen = 0;
        for line in golden.lines().filter_map(|l| l.strip_prefix("system\t")) {
            let (env, expected) = line.split_once('\t').unwrap();
            let get = |name: &str| {
                env.split(' ')
                    .filter_map(|pair| pair.split_once('='))
                    .find(|(key, _)| *key == name)
                    .map(|(_, value)| value.to_owned())
            };
            let lang = system_column(get).map_or("en", |i| LANGUAGES[i].0);
            assert_eq!(lang, expected, "{env}");
            seen += 1;
        }
        assert!(seen > 20);
    }
}
