//! The channel of a claimed parameter and the registration that cites it (the pilot script's
//! `_hp_fast_field` for an unmarked builtin scalar, and the agreement loop of
//! `_hp_certificates`; lane 6 port, S2; Refs #845).
//!
//! Without a marker, a formal named by the path template is a path parameter and any other is
//! a query parameter (the script's `site.captures` test, per registration). The handler claims
//! the name only when every registration agrees on the channel; the read cites the first
//! registration (by script site position) whose path and prefix are exact.
use super::formal::{Formal, Scalar};
use super::registration::Registration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Channel {
    Path,
    Query,
}

impl Channel {
    pub fn name(self) -> &'static str {
        match self {
            Self::Path => "path",
            Self::Query => "query",
        }
    }
}

/// A claimed parameter: its type, its channel and the registration that cites its reads.
pub(super) struct Field<'a, 't> {
    pub formal: &'a Formal<'t>,
    pub scalar: Scalar,
    pub channel: Channel,
    pub cited: &'a Registration,
}

/// `self` and `cls` are never claimed (`_hp_certificates`).
const RESERVED: &[&str] = &["self", "cls"];

/// The claims of a handler's scalar formals over its registrations (in script site order).
pub(super) fn fields<'a, 't>(
    scalars: &[(&'a Formal<'t>, Scalar)],
    registrations: &[&'a Registration],
) -> Vec<Field<'a, 't>> {
    let mut out = Vec::new();
    for &(formal, scalar) in scalars {
        if RESERVED.contains(&formal.name.as_str()) {
            continue;
        }
        let channel_at = |registration: &Registration| {
            let captured = (registration.captures.iter()).any(|(name, _)| *name == formal.name);
            if captured {
                Channel::Path
            } else {
                Channel::Query
            }
        };
        let Some(first) = registrations.first() else {
            continue;
        };
        let channel = channel_at(first);
        if registrations.iter().any(|r| channel_at(r) != channel) {
            continue;
        }
        if let Some(&cited) = registrations.iter().find(|r| r.exact) {
            out.push(Field {
                formal,
                scalar,
                channel,
                cited,
            });
        }
    }
    out
}
