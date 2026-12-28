use super::{tokenize_seq, ArityMacros, Body, Parsed, Tok};
use std::collections::BTreeSet;

type Use = (String, usize);
pub(super) type Definition = Vec<Option<Vec<Use>>>;

pub(super) fn definition(p: &Parsed<'_>, body: &Body, tokens: &[Tok]) -> Option<Definition> {
    let params = p.params.as_ref()?;
    if !body.ok
        || body.paste
        || p.bad_params
        || p.malformed
        || p.complex
        || params.iter().any(|name| name == "__VA_ARGS__")
        || params.iter().collect::<BTreeSet<_>>().len() != params.len()
    {
        return None;
    }
    let mut groups = Vec::new();
    let mut uses = vec![Ok(None); params.len()];
    for (i, tok) in tokens.iter().enumerate() {
        let prev = i.checked_sub(1).and_then(|j| tokens.get(j));
        match tok {
            Tok::Open => groups.push((prev, 0)),
            Tok::Close => {
                groups.pop()?;
            }
            Tok::Comma => {
                if let Some((_, index)) = groups.last_mut() {
                    *index += 1;
                }
            }
            Tok::Ident(name, false) => {
                let Some(index) = params.iter().position(|p| p == name) else {
                    continue;
                };
                let whole = matches!(prev, Some(Tok::Open | Tok::Comma))
                    && matches!(tokens.get(i + 1), Some(Tok::Comma | Tok::Close));
                if !whole || groups.is_empty() {
                    uses[index] = Err(());
                } else if let Ok(entry) = &mut uses[index] {
                    let deps = entry.get_or_insert_with(Vec::new);
                    deps.extend(groups.iter().filter_map(|(callee, arg)| match callee {
                        Some(Tok::Ident(name, _)) => Some((name.clone(), *arg)),
                        _ => None,
                    }));
                }
            }
            _ => {}
        }
    }
    groups.is_empty().then(|| {
        uses.into_iter()
            .map(|entry| {
                entry
                    .ok()
                    .flatten()
                    .filter(|deps| deps.iter().all(|(name, _)| !params.contains(name)))
            })
            .collect()
    })
}

impl ArityMacros {
    pub(crate) fn has_member_macro(&self, name: &str) -> bool {
        self.incomplete || self.forwarding.contains_key(name)
    }

    /// Count preprocessing arguments up to the call. Only parentheses protect commas.
    pub(crate) fn forwards_at(&self, name: &str, prefix: &str) -> bool {
        let mut tokens = Vec::new();
        if !tokenize_seq(prefix, true, Some(&mut tokens)).ok {
            return false;
        }
        let (mut depth, mut index) = (0, 0);
        for token in tokens {
            match token {
                Tok::Open => depth += 1,
                Tok::Close => depth -= 1,
                Tok::Comma if depth == 1 => index += 1,
                _ => {}
            }
        }
        depth > 0 && self.forwards(name, index, 4).is_some()
    }

    fn forwards(&self, name: &str, index: usize, depth: usize) -> Option<()> {
        if let Some(definitions) = self.forwarding.get(name) {
            let depth = depth.checked_sub(1)?;
            for def in definitions {
                for (name, arg) in def.as_ref()?.get(index)?.as_ref()? {
                    self.forwards(name, *arg, depth)?;
                }
            }
        }
        Some(())
    }
}
