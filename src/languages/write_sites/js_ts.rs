//! JavaScript, TypeScript and TSX write-site tables: slice S0b (#1093). Until then no table, so the
//! relation and its trace are silent for these languages.
use super::Table;
use crate::languages::Language;

pub(super) fn table(_language: Language) -> Option<&'static Table> {
    None
}
