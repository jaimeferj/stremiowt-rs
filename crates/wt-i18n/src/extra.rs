//! Texts the original does not have. Add yours here, by hand; `table.rs` is generated.

use crate::LANGUAGES;

/// French first, it is the key, then the other languages in the order of [`LANGUAGES`]:
/// fr, en, es, pt, zh, hi, ar, bn, ru, id, de, it, tr, pl, cs. Leave `""` for one that is missing: English is shown
/// instead, so always give that one.
pub(crate) static EXTRA: &[[&str; LANGUAGES.len()]] = &[];
