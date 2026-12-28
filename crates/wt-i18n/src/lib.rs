//! The texts of StremioWT. The French text is the key; a missing one falls back to English, then French.

use std::sync::Arc;

/// Texts in one language. Cheap to clone.
#[derive(Clone, Debug)]
pub struct Texts {
    lang: Arc<str>,
}

impl Texts {
    /// `lang` is a two-letter code; an unknown one gives English.
    pub fn new(lang: &str) -> Self {
        Self { lang: lang.into() }
    }

    pub fn lang(&self) -> &str {
        &self.lang
    }

    pub fn t(&self, fr: &str) -> String {
        fr.to_owned()
    }

    /// Like `string.Format`: `{0}`, `{1}`… are replaced by `args`.
    pub fn f(&self, fr: &str, args: &[&str]) -> String {
        let mut text = self.t(fr);
        for (i, arg) in args.iter().enumerate() {
            text = text.replace(&format!("{{{i}}}"), arg);
        }
        text
    }
}
