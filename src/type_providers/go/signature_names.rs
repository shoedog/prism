//! The names of a canonical signature that carry no package.

use super::{CanonNameKind, CanonSignatureToken, GoTypeProvider};

impl GoTypeProvider {
    /// The names written without an import path: a type of the signature's own package, or a
    /// name whose package was not proved.
    pub(crate) fn bare_signature_names(signature: &str) -> Vec<String> {
        let tokens = Self::canon_signature_tokens(signature).unwrap_or_default();
        let names = tokens.into_iter().filter_map(|token| match token {
            CanonSignatureToken::Name {
                kind: CanonNameKind::Bare,
                name,
                ..
            } => Some(name),
            _ => None,
        });
        names.collect()
    }
}
