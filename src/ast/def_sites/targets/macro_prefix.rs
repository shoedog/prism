//! Parent-independent S7 check. The paired raw parentheses survive braces,
//! recovered declaration boundaries and adjacent producer invocations.
use super::tokens::Token::{self, *};
use super::*;

const UNCERTAIN: &str = "macro-prefix-uncertain";
const BUDGET: &str = "macro-prefix-budget";
const MAX_BYTES: usize = 1 << 20;
const DEPTH: usize = 512;

#[derive(Debug)]
pub(in crate::ast::def_sites) struct Exposure {
    pub spelling: String,
    pub reason: &'static str,
    pub count: usize,
}

// Bound total prefix input per request independent of selected owners/lines.
// Every candidate has its own '?' byte. Compute once, only on demand.
pub(super) fn affordable(source: &str) -> bool {
    source.len() <= 64 * MAX_BYTES
        && source
            .matches('?')
            .count()
            .checked_mul(source.len().min(MAX_BYTES))
            .is_some_and(|n| n <= 64 * MAX_BYTES)
}

// Accept only complete directives at neutral boundaries and definition-only
// conditionals. A branch containing code is an unsupported join. Never pair
// an opener in one arm with a closer in another.
#[derive(Default)]
struct Directives {
    in_line: bool,
    directive: bool,
    need_name: bool,
    seen_else: Vec<bool>,
}

impl Directives {
    fn skip(&mut self, token: Token<'_>, neutral: bool) -> Proof<bool> {
        if matches!(token, Punct(b'\n')) {
            if self.need_name {
                return Err(UNCERTAIN);
            }
            self.directive = false;
            self.in_line = false;
            return Ok(true);
        }
        if !self.in_line && matches!(token, Punct(b'#')) {
            if !neutral {
                return Err(UNCERTAIN);
            }
            self.directive = true;
            self.need_name = true;
            self.in_line = true;
            return Ok(true);
        }
        self.in_line = true;
        if self.need_name {
            self.need_name = false;
            match token {
                Word("define" | "undef") => (),
                Word("include" | "pragma") if self.seen_else.is_empty() => (),
                Word("if" | "ifdef" | "ifndef") => {
                    if self.seen_else.len() == DEPTH {
                        return Err(BUDGET);
                    }
                    self.seen_else.push(false);
                }
                Word(word @ ("else" | "elif")) if self.seen_else.last() == Some(&false) => {
                    *self.seen_else.last_mut().ok_or(UNCERTAIN)? = word == "else";
                }
                Word("endif") => {
                    self.seen_else.pop().ok_or(UNCERTAIN)?;
                }
                _ => return Err(UNCERTAIN),
            }
        }
        if !self.directive && (!self.seen_else.is_empty() || matches!(token, Punct(b'#'))) {
            return Err(UNCERTAIN);
        }
        Ok(self.directive)
    }
}

pub(in crate::ast::def_sites) fn check(
    census: &CMacroCensus,
    source: &str,
    at: usize,
) -> Proof<Option<Exposure>> {
    if census.is_empty() {
        return Ok(None);
    }
    if at > MAX_BYTES {
        return Err(BUDGET);
    }
    // Include the actual opening token so a line comment cannot silently
    // consume it. Never project normalized positions back into the source.
    let raw = source
        .get(..=at)
        .filter(|s| s.ends_with('('))
        .ok_or(UNCERTAIN)?;
    if raw
        .split(['\n', '\r'])
        .any(|line| line.trim_end().ends_with('\\'))
    {
        return Err(UNCERTAIN);
    }
    let normalized = tokens::normalized(raw).map_err(|_| UNCERTAIN)?;
    let text = normalized.strip_suffix('(').ok_or(UNCERTAIN)?;
    let mut exposure: Option<Exposure> = None;
    let mut groups = Vec::new();
    let mut head = false;
    let mut directives = Directives::default();
    tokens::scan(text, |token| {
        if directives.skip(token, !head && groups.is_empty())? {
            return Ok(());
        }
        head = match token {
            Word(name) => {
                if let Some(facts) = census.get(name) {
                    if facts.paren_open {
                        return Err(UNCERTAIN);
                    }
                    if facts.poisoned || facts.unbalanced {
                        let entry = exposure.get_or_insert_with(|| Exposure {
                            spelling: name.to_owned(),
                            reason: if facts.poisoned {
                                "poisoned"
                            } else {
                                "unbalanced"
                            },
                            count: 0,
                        });
                        entry.count += 1;
                    }
                    true
                } else {
                    false
                }
            }
            Punct(b'(') => {
                if groups.len() == DEPTH {
                    return Err(BUDGET);
                }
                groups.push(head);
                false
            }
            Punct(b')') => groups.pop().ok_or(UNCERTAIN)?,
            _ => false,
        };
        Ok(())
    })
    .map_err(|e| if e == BUDGET { BUDGET } else { UNCERTAIN })?;
    if directives.directive || !directives.seen_else.is_empty() {
        return Err(UNCERTAIN);
    }
    if head || groups.contains(&true) {
        return Err("enclosing-macro");
    }
    Ok(exposure)
}
