//! The annotation grammar of the Go truth matrix (port of `compare.py`'s `parse_fixture`).
//!
//! ```text
//! // T: <var> <dtag>><utag> <sym> ; <dtag>><utag> <sym> ; <var2> ...   (rows for the next func)
//! <code> // @tag [@tag ...]                                            (line tags, scoped to that func)
//! ```
//! `sym`: `+` def reaches use at run time; `-` never reaches; `!` must not be `exact`
//! (model-dependent); `~` reaches only through a redefinition prism does not connect; `?` out of
//! model, report only. A `T:` comment applies to the next `func`; a tag names a line inside the
//! function that carries it and may be used once per function.

use std::collections::BTreeMap;

/// The truth symbol of one row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sym {
    Reaches,
    Never,
    NotExact,
    Indirect,
    Report,
}

impl Sym {
    pub fn parse(s: &str) -> Option<Sym> {
        Some(match s {
            "+" => Sym::Reaches,
            "-" => Sym::Never,
            "!" => Sym::NotExact,
            "~" => Sym::Indirect,
            "?" => Sym::Report,
            _ => return None,
        })
    }

    pub fn as_char(self) -> char {
        match self {
            Sym::Reaches => '+',
            Sym::Never => '-',
            Sym::NotExact => '!',
            Sym::Indirect => '~',
            Sym::Report => '?',
        }
    }
}

/// One truth row: variable `var` of `func`, def on line `dline`, use on line `uline`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub func: String,
    pub var: String,
    pub dline: usize,
    pub uline: usize,
    pub sym: Sym,
    pub dtag: String,
    pub utag: String,
}

/// A `func` and the line span it owns (from its `func` line to the line before the next one).
#[derive(Clone, Debug)]
pub struct Scope {
    pub func: String,
    pub start: usize,
    pub end: usize,
    /// Lines carrying a tag.
    pub tagged: Vec<usize>,
    pub rows: usize,
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// `func (?:\([^)]*\) )?(\w+)` anchored at the line start.
fn func_name(text: &str) -> Option<String> {
    let mut rest = text.strip_prefix("func ")?;
    if rest.starts_with('(') {
        let close = rest.find(')')?;
        if let Some(after) = rest[close + 1..].strip_prefix(' ') {
            rest = after;
        }
    }
    let name: String = rest.chars().take_while(|c| is_word(*c)).collect();
    (!name.is_empty()).then_some(name)
}

fn line_tags(text: &str) -> Vec<String> {
    let Some(at) = text.find("//") else {
        return Vec::new();
    };
    let comment: Vec<char> = text[at + 2..].chars().collect();
    let mut tags = Vec::new();
    let mut i = 0;
    while i < comment.len() {
        if comment[i] == '@' {
            let word: String = comment[i + 1..]
                .iter()
                .take_while(|c| is_word(**c))
                .collect();
            if !word.is_empty() {
                i += word.chars().count();
                tags.push(word);
            }
        }
        i += 1;
    }
    tags
}

fn rows_of(
    file: &str,
    scope: &str,
    spec: &str,
    tags: &BTreeMap<String, usize>,
) -> Result<Vec<Row>, String> {
    let mut rows = Vec::new();
    let mut var: Option<String> = None;
    for part in spec.split(';') {
        let mut toks: Vec<&str> = part.split_whitespace().collect();
        if toks.is_empty() {
            continue;
        }
        if !toks[0].contains('>') {
            var = Some(toks.remove(0).to_owned());
        }
        let [pair, sym] = toks[..] else {
            return Err(format!("{file}: {scope}: malformed row `{}`", part.trim()));
        };
        let (d, u) = pair
            .split_once('>')
            .filter(|(_, u)| !u.contains('>'))
            .ok_or_else(|| format!("{file}: {scope}: malformed pair `{pair}`"))?;
        let mut line_of = |t: &str| {
            tags.get(t)
                .copied()
                .ok_or_else(|| format!("{file}: {scope}: unknown tag {t}"))
        };
        let (dline, uline) = (line_of(d)?, line_of(u)?);
        rows.push(Row {
            func: scope.to_owned(),
            var: var
                .clone()
                .ok_or_else(|| format!("{file}: {scope}: row `{}` has no variable", part.trim()))?,
            dline,
            uline,
            sym: Sym::parse(sym)
                .ok_or_else(|| format!("{file}: {scope}: unknown symbol `{sym}`"))?,
            dtag: d.to_owned(),
            utag: u.to_owned(),
        });
    }
    Ok(rows)
}

/// Parse one fixture file into its rows (in file order) and its function scopes.
pub fn parse_fixture(file: &str, source: &str) -> Result<(Vec<Row>, Vec<Scope>), String> {
    struct Open {
        func: String,
        specs: Vec<String>,
        tags: BTreeMap<String, usize>,
        start: usize,
        end: usize,
    }
    let mut pending: Vec<String> = Vec::new();
    let mut open: Option<Open> = None;
    let mut done: Vec<Open> = Vec::new();
    for (i, text) in source.split('\n').enumerate() {
        let no = i + 1;
        if let Some(spec) = text.trim_start().strip_prefix("// T: ") {
            pending.push(spec.to_owned());
            continue;
        }
        if let Some(func) = func_name(text) {
            done.extend(open.take());
            open = Some(Open {
                func,
                specs: std::mem::take(&mut pending),
                tags: BTreeMap::new(),
                start: no,
                end: no,
            });
        }
        if let Some(scope) = open.as_mut() {
            scope.end = no;
            for tag in line_tags(text) {
                if scope.tags.insert(tag.clone(), no).is_some() {
                    return Err(format!(
                        "{file}:{no}: duplicate tag @{tag} in {}",
                        scope.func
                    ));
                }
            }
        }
    }
    if !pending.is_empty() {
        return Err(format!("{file}: `// T:` comment with no function after it"));
    }
    done.extend(open);
    let mut rows = Vec::new();
    let mut scopes = Vec::new();
    for sc in done {
        let mut n = 0;
        for spec in &sc.specs {
            let r = rows_of(file, &sc.func, spec, &sc.tags)?;
            n += r.len();
            rows.extend(r);
        }
        scopes.push(Scope {
            func: sc.func,
            start: sc.start,
            end: sc.end,
            tagged: sc.tags.values().copied().collect(),
            rows: n,
        });
    }
    Ok((rows, scopes))
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str = "package p\n\n// T: x d1>u1 + ; d2>u1 -\nfunc f() {\n\tx := 1 // @d1\n\tx = 2 // @d2\n\tuse(x) // @u1\n}\n";

    #[test]
    fn parses_rows_with_the_carried_variable() {
        let (rows, scopes) = parse_fixture("a.go", GOOD).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(
            (
                rows[1].var.as_str(),
                rows[1].dline,
                rows[1].uline,
                rows[1].sym
            ),
            ("x", 6, 7, Sym::Never)
        );
        assert_eq!((scopes[0].func.as_str(), scopes[0].rows), ("f", 2));
    }

    #[test]
    fn rejects_an_unknown_tag() {
        let src = GOOD.replace("d2>u1 -", "d9>u1 -");
        let err = parse_fixture("a.go", &src).unwrap_err();
        assert!(err.contains("unknown tag d9"), "{err}");
    }

    #[test]
    fn rejects_a_duplicate_tag_in_one_function() {
        let src = GOOD.replace("@d2", "@d1");
        let err = parse_fixture("a.go", &src).unwrap_err();
        assert!(err.contains("duplicate tag @d1 in f"), "{err}");
    }

    #[test]
    fn the_same_tag_may_repeat_in_another_function() {
        let src =
            format!("{GOOD}\n// T: y d1>u1 +\nfunc g() {{\n\ty := 1 // @d1\n\tuse(y) // @u1\n}}\n");
        assert_eq!(parse_fixture("a.go", &src).unwrap().0.len(), 3);
    }

    #[test]
    fn rejects_an_unknown_symbol_a_missing_variable_and_a_dangling_spec() {
        for (from, to, needle) in [
            ("d1>u1 +", "d1>u1 *", "unknown symbol"),
            ("// T: x d1>u1 +", "// T: d1>u1 +", "no variable"),
            ("d1>u1 +", "d1>u1", "malformed row"),
            ("d1>u1 +", "d1>u1>u1 +", "malformed pair"),
        ] {
            let err = parse_fixture("a.go", &GOOD.replace(from, to)).unwrap_err();
            assert!(err.contains(needle), "{needle}: {err}");
        }
        let err = parse_fixture("a.go", &format!("{GOOD}// T: x d1>u1 +\n")).unwrap_err();
        assert!(err.contains("no function"), "{err}");
    }

    #[test]
    fn method_receivers_name_the_function() {
        assert_eq!(func_name("func (t *T) M() {").as_deref(), Some("M"));
        assert_eq!(func_name("func plain(a int) {").as_deref(), Some("plain"));
        assert_eq!(func_name("  func nested() {"), None);
    }
}
