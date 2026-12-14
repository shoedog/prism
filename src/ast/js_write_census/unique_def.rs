//! The census's answer to one question of the JS stable-local adapter: is this Def token the one
//! declaration of its spelling in the owner, with no other binding occurrence anywhere in the owner
//! subtree (nested callables, parameters, patterns and loop targets included)?
//!
//! The predicate is `alias_cert::sole_declaration`, the check the alias target already passes. No
//! alias admission runs. The census refuses whole owners on parse errors, escaped name tokens and
//! unclassified targets; those owners get `OwnerRefused`. Inert: nothing here moves a label or edge.

use super::alias_cert::{sole_declaration, Reason};
use super::tables::Tables;
use super::walk::{census_with, Form};
use crate::ast::ParsedFile;
use tree_sitter::Node;

/// Why the census does not certify the Def token.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum UniqueDefRefusal {
    /// The census refused the owner (parse error, escaped name token, unclassified target).
    OwnerRefused,
    /// The spelling is written or updated as a whole somewhere in the owner.
    Rebound,
    /// The owner has no declaration of the spelling.
    Unresolved,
    /// The owner declares the spelling more than once.
    Redeclared,
    /// The one declaration is not at the given token range.
    TokenMismatch,
}

impl ParsedFile {
    /// Whether `token` (the full byte range of the Def identifier) is the sole declaration of `name`
    /// in `owner`'s subtree according to the JS/TS/TSX write census.
    pub fn js_unique_def(
        &self,
        owner: &Node<'_>,
        name: &str,
        token: std::ops::Range<usize>,
    ) -> Result<(), UniqueDefRefusal> {
        let census = census_with(self, Tables::shared(), *owner, false);
        if census.refused() {
            return Err(UniqueDefRefusal::OwnerRefused);
        }
        match sole_declaration(&census.sites, name, usize::MAX) {
            Ok(site)
                if site.form == Form::Declare && (site.target_start..site.target_end) == token =>
            {
                Ok(())
            }
            Ok(_) => Err(UniqueDefRefusal::TokenMismatch),
            Err(Reason::TargetRebound) => Err(UniqueDefRefusal::Rebound),
            Err(Reason::TargetUnresolved) => Err(UniqueDefRefusal::Unresolved),
            Err(_) => Err(UniqueDefRefusal::Redeclared),
        }
    }
}
