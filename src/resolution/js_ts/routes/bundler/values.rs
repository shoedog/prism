//! The alias tables of a bundler or test-runner configuration, with the path each entry names.
//! A table is an object or array literal, `const` names of one and conditionals of these; a value
//! is read by the closed list of [`Reader::value`]. Nothing is executed. Whatever else a file
//! does with a table leaves its tables open.
use super::super::super::paths_syntax::{dir, norm};
use super::ALIAS_KEYS;
use std::collections::BTreeSet;
use tree_sitter::Node;

#[derive(Debug)]
pub(super) enum Key {
    /// A string, which tools match by different rules (`bundler/alias.rs`).
    Name(String),
    /// A regular expression; `None` for one this crate cannot read, which may match.
    Pattern(Option<regex::Regex>),
}

#[derive(Debug)]
pub(super) struct Entry {
    /// Of jest's `moduleNameMapper`: the value replaces the whole specifier.
    pub(super) mapper: bool,
    pub(super) key: Key,
    /// A repository-relative path, `$1` and `*` unexpanded.
    pub(super) value: Option<String>,
}

/// Every entry of the tables one configuration spells.
#[derive(Debug, Default)]
pub(super) struct Tables {
    pub(super) entries: Vec<Entry>,
    /// A table was not read completely, or the file may change one.
    pub(super) open: bool,
    /// A part of a table is in a form the reader of the names (`bundler.rs`) does not follow, so
    /// the text may hold an entry that nothing names.
    pub(super) hidden: bool,
    pub(super) alias_extensions: BTreeSet<String>,
    pub(super) package_extensions: Extensions,
}

#[derive(Debug, Default)]
pub(super) struct Extensions {
    pub(super) possible: BTreeSet<String>,
    // Shared by all lists. An unread list allows nothing, and no list imposes no restriction.
    pub(super) common: Option<BTreeSet<String>>,
}

impl Extensions {
    fn read(&mut self, items: impl Iterator<Item = Option<String>>) {
        let mut complete = true;
        let mut list: BTreeSet<_> = items
            .filter_map(|item| {
                complete &= item.is_some();
                item
            })
            .collect();
        self.possible.extend(list.iter().cloned());
        if !complete {
            list.clear();
        }
        if let Some(common) = &mut self.common {
            common.retain(|ext| list.contains(ext));
        } else {
            self.common = Some(list);
        }
    }
}

/// How the text holds a table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Held {
    Value,
    /// The right side of an assignment.
    Assigned,
    /// The argument of a call of `alias` (`@rollup/plugin-alias`).
    Called,
}

/// Whether every engine gives the regular expression `source` one meaning: `^`, plain text and
/// the four usual captures, and an optional `$`. jest's value replaces the whole specifier
/// wherever the expression matches, so there the `^` may be missing.
fn plain_shape(mapper: bool, source: &str) -> bool {
    const GROUPS: [&str; 4] = ["(.*)", "(.*?)", "(.+)", "([^/]+)"];
    const TEXT: [&str; 3] = ["\\/", "\\.", "\\-"];
    let mut rest = match source.strip_prefix('^') {
        Some(rest) => rest,
        None if mapper => source,
        None => return false,
    };
    while !matches!(rest, "" | "$") {
        let known = GROUPS.iter().chain(&TEXT);
        let plain = |c: char| c.is_ascii_alphanumeric() || "@~_-/".contains(c);
        let Some(next) = known
            .into_iter()
            .find_map(|k| rest.strip_prefix(k))
            .or_else(|| rest.strip_prefix(plain))
        else {
            return false;
        };
        rest = next;
    }
    true
}

/// An entry of a regular expression; outside the plain shapes its value counts as unread.
fn pattern(mapper: bool, source: &str, prefix: &str, value: Option<String>) -> Entry {
    Entry {
        mapper,
        key: Key::Pattern(regex::Regex::new(&format!("{prefix}{source}")).ok()),
        value: value.filter(|_| plain_shape(mapper, source)),
    }
}

struct Reader<'s> {
    source: &'s str,
    root: Node<'s>,
    /// The directory of the configuration.
    dir: &'s str,
    /// jest's `rootDir`, `None` when it is not known ([`Reader::jest_root`]).
    root_dir: Option<String>,
}

fn walk<'t>(root: Node<'t>, visit: &mut dyn FnMut(Node<'t>)) {
    let mut pending = vec![root];
    while let Some(n) = pending.pop() {
        visit(n);
        let mut cursor = n.walk();
        pending.extend(n.named_children(&mut cursor));
    }
}

/// The expression inside parentheses and erased TypeScript wrappers.
fn peel(mut n: Node<'_>) -> Node<'_> {
    while matches!(
        n.kind(),
        "parenthesized_expression" | "as_expression" | "satisfies_expression"
    ) {
        let mut cursor = n.walk();
        let inner = n.named_children(&mut cursor).find(|c| !c.is_extra());
        let Some(inner) = inner else { break };
        n = inner;
    }
    n
}

fn children(n: Node<'_>) -> Vec<Node<'_>> {
    let mut cursor = n.walk();
    n.named_children(&mut cursor)
        .filter(|c| !c.is_extra())
        .collect()
}

/// Whether the identifier `n` below `parent` declares or writes its name.
fn binds(n: Node<'_>, parent: Node<'_>) -> bool {
    let field = |f: &str| parent.child_by_field_name(f) == Some(n);
    match parent.kind() {
        "variable_declarator"
        | "function_declaration"
        | "class_declaration"
        | "function_expression"
        | "generator_function_declaration"
        | "enum_declaration" => field("name"),
        "assignment_expression" | "augmented_assignment_expression" | "for_in_statement" => {
            field("left")
        }
        "arrow_function" => field("parameter"),
        "assignment_pattern" => field("left"),
        "pair_pattern" => field("value"),
        "import_specifier" => field("alias") || parent.child_by_field_name("alias").is_none(),
        "required_parameter" | "optional_parameter" => field("pattern"),
        "update_expression"
        | "formal_parameters"
        | "rest_pattern"
        | "array_pattern"
        | "object_pattern"
        | "catch_clause"
        | "import_clause"
        | "namespace_import"
        | "import_require_clause"
        | "import_alias" => true,
        _ => n.kind() == "shorthand_property_identifier_pattern",
    }
}

impl<'s> Reader<'s> {
    fn text(&self, n: Node<'_>) -> &'s str {
        &self.source[n.byte_range()]
    }

    /// The text of a string literal without an escape.
    fn string(&self, n: Node<'_>) -> Option<&'s str> {
        let t = self.text(n);
        let plain = match n.kind() {
            "string" => !t.contains('\\'),
            "template_string" => !t.contains(['\\', '$']),
            _ => false,
        };
        plain.then(|| &t[1..t.len() - 1])
    }

    /// A property key. A string may spell a regular expression with doubled backslashes; any
    /// other escape is not read.
    fn key(&self, n: Node<'_>) -> Option<String> {
        match n.kind() {
            "property_identifier" | "shorthand_property_identifier" => {
                (!self.text(n).contains('\\')).then(|| self.text(n).to_owned())
            }
            "string" => {
                let t = self.text(n);
                let t = t[1..t.len() - 1].replace("\\\\", "\u{0}");
                (!t.contains('\\')).then(|| t.replace('\u{0}', "\\"))
            }
            _ => None,
        }
    }

    /// The places that declare or write `name`.
    fn bindings(&self, name: &str) -> Vec<Node<'s>> {
        let mut out = Vec::new();
        walk(self.root, &mut |n| {
            let identifier = matches!(
                n.kind(),
                "identifier" | "shorthand_property_identifier_pattern" | "type_identifier"
            );
            if identifier && self.text(n) == name && n.parent().is_some_and(|p| binds(n, p)) {
                out.push(n);
            }
        });
        out
    }

    /// The initializer of the one `const` that binds `name`.
    fn constant(&self, name: &str) -> Option<Node<'s>> {
        let [one] = self.bindings(name)[..] else {
            return None;
        };
        let declarator = one.parent().filter(|p| p.kind() == "variable_declarator")?;
        self.of_const(declarator)?;
        declarator.child_by_field_name("value")
    }

    fn of_const(&self, declarator: Node<'_>) -> Option<()> {
        let kind = declarator.parent()?.child_by_field_name("kind")?;
        (self.text(kind) == "const").then_some(())
    }

    /// `require('<module>')` of one of `modules`, by the unshadowed `require`.
    fn requires(&self, n: Node<'_>, modules: &[&str]) -> bool {
        n.kind() == "call_expression"
            && n.child_by_field_name("function")
                .is_some_and(|f| self.text(f) == "require")
            && n.child_by_field_name("arguments").is_some_and(|a| {
                matches!(children(a)[..], [one] if self.string(one).is_some_and(|m| modules.contains(&m)))
            })
            && self.bindings("require").is_empty()
    }

    /// Whether `callee` is the function `name` of a Node module: a named import, a member of
    /// its default or namespace import, or the same through `require`; the local bound once.
    fn library(&self, callee: Node<'_>, modules: &[&str], name: &str) -> bool {
        let from = |n: Node<'_>| {
            std::iter::successors(n.parent(), |p| p.parent())
                .find(|p| p.kind() == "import_statement")
                .and_then(|p| p.child_by_field_name("source"))
                .and_then(|s| self.string(s))
                .is_some_and(|m| modules.contains(&m))
        };
        let required = |n: Node<'_>| {
            let declarator = n
                .parent()
                .filter(|p| p.kind() == "variable_declarator" && self.of_const(*p).is_some());
            declarator
                .and_then(|d| d.child_by_field_name("value"))
                .is_some_and(|v| self.requires(v, modules))
        };
        match callee.kind() {
            "identifier" => {
                let bound = self.bindings(self.text(callee));
                let ([one], Some(parent)) = (&bound[..], bound.first().and_then(|b| b.parent()))
                else {
                    return false;
                };
                let one = *one;
                let named = |field: &str| {
                    parent
                        .child_by_field_name(field)
                        .is_some_and(|k| self.text(k) == name)
                };
                match parent.kind() {
                    "import_specifier" => named("name") && from(one),
                    "object_pattern" => self.text(one) == name && required(parent),
                    "pair_pattern" => named("key") && parent.parent().is_some_and(required),
                    _ => false,
                }
            }
            "member_expression" => {
                let module = |object: Node<'_>| {
                    if object.kind() != "identifier" {
                        return self.requires(object, modules);
                    }
                    let [one] = self.bindings(self.text(object))[..] else {
                        return false;
                    };
                    match one.parent().map(|p| p.kind()) {
                        Some("import_clause" | "namespace_import") => from(one),
                        Some("variable_declarator") => required(one),
                        _ => false,
                    }
                };
                let field = |f| callee.child_by_field_name(f);
                field("property").is_some_and(|p| self.text(p) == name)
                    && field("object").is_some_and(module)
            }
            _ => false,
        }
    }

    fn is(&self, n: Node<'_>, text: &str) -> bool {
        self.text(n).split_whitespace().collect::<String>() == text
    }

    /// `new URL('<literal>', import.meta.url)`.
    fn url(&self, n: Node<'_>) -> Option<String> {
        let global = n.kind() == "new_expression"
            && self.is(n.child_by_field_name("constructor")?, "URL")
            && (self.bindings("URL").is_empty()
                || self.library(
                    n.child_by_field_name("constructor")?,
                    &["url", "node:url"],
                    "URL",
                ));
        let args = children(n.child_by_field_name("arguments")?);
        let [relative, base] = args[..] else {
            return None;
        };
        let relative = self.string(relative)?;
        (global && self.is(base, "import.meta.url") && !relative.contains(['%', '?', '#']))
            .then(|| norm(self.dir, relative))?
    }

    /// The path a replacement names, relative to the repository root. The closed list:
    /// `__dirname`, `import.meta.dirname` and `dirname(fileURLToPath(import.meta.url))`;
    /// `path.resolve`/`path.join` of a readable value with string literals; a `URL` of a
    /// literal against `import.meta.url`, through `fileURLToPath` or `.pathname`; the one
    /// `const` that holds a readable value; `<rootDir>/..` in jest's table.
    fn value(&self, n: Node<'_>, mapper: bool, depth: usize) -> Option<String> {
        let n = peel(n);
        let path = ["path", "node:path"];
        let url = ["url", "node:url"];
        match n.kind() {
            "string" if mapper => {
                let rest = self.string(n)?.strip_prefix("<rootDir>")?;
                (rest.is_empty() || rest.starts_with('/'))
                    .then(|| norm(self.root_dir.as_deref()?, rest.trim_start_matches('/')))?
            }
            "identifier" => {
                let name = self.text(n);
                if name == "__dirname" && self.bindings(name).is_empty() {
                    return Some(self.dir.to_owned());
                }
                (depth < 3).then(|| self.value(self.constant(name)?, mapper, depth + 1))?
            }
            "member_expression" if self.is(n, "import.meta.dirname") => Some(self.dir.to_owned()),
            "member_expression" => {
                let pathname = self.is(n.child_by_field_name("property")?, "pathname");
                pathname.then(|| self.url(n.child_by_field_name("object")?))?
            }
            "call_expression" => {
                let callee = n.child_by_field_name("function")?;
                let args = children(n.child_by_field_name("arguments")?);
                if self.library(callee, &url, "fileURLToPath") {
                    let [one] = args[..] else { return None };
                    return self.url(one);
                }
                if self.library(callee, &path, "dirname") {
                    let [one] = args[..] else { return None };
                    let inner = one.kind() == "call_expression"
                        && self.library(
                            one.child_by_field_name("function")?,
                            &url,
                            "fileURLToPath",
                        );
                    let of = children(one.child_by_field_name("arguments")?);
                    return (inner && matches!(of[..], [u] if self.is(u, "import.meta.url")))
                        .then(|| self.dir.to_owned());
                }
                if !["resolve", "join"]
                    .iter()
                    .any(|f| self.library(callee, &path, f))
                {
                    return None;
                }
                let (first, rest) = args.split_first()?;
                let mut at = self.value(*first, false, depth)?;
                for part in rest {
                    at = norm(&at, self.string(*part)?)?;
                }
                Some(at)
            }
            _ => None,
        }
    }

    fn entry(&self, mapper: bool, key: String, value: Option<String>) -> Entry {
        if mapper {
            return pattern(true, &key, "", value);
        }
        Entry {
            mapper,
            key: Key::Name(key),
            value,
        }
    }

    /// An entry of an object table; `None` for a spread or a computed key.
    fn object_item(&self, mapper: bool, item: Node<'_>) -> Option<Entry> {
        let (key, value) = match item.kind() {
            "pair" => (
                item.child_by_field_name("key")?,
                item.child_by_field_name("value")
                    .and_then(|v| self.value(v, mapper, 0)),
            ),
            "method_definition" => (item.child_by_field_name("name")?, None),
            "shorthand_property_identifier" => {
                let value = self.constant(self.text(item));
                (item, value.and_then(|v| self.value(v, mapper, 1)))
            }
            _ => return None,
        };
        Some(self.entry(mapper, self.key(key)?, value))
    }

    /// `{ find, replacement }` (Vite, Rollup) or `{ name, alias }` (webpack); `None` without a
    /// readable key. A member of another name (`customResolver`, `onlyModule`) or a repeated
    /// one leaves the value unread.
    fn array_item(&self, item: Node<'_>) -> Option<Entry> {
        let (mut key, mut value, mut known) = (None, None, true);
        for pair in children(peel(item)) {
            let name = pair.child_by_field_name("key").and_then(|k| self.key(k));
            let v = pair.child_by_field_name("value");
            match (name.as_deref(), v) {
                (Some("find" | "name"), Some(v)) if key.is_none() => key = Some(peel(v)),
                (Some("replacement" | "alias"), Some(v)) if value.is_none() => value = Some(v),
                _ => known = false,
            }
        }
        let value = value
            .filter(|_| known)
            .and_then(|v| self.value(v, false, 0));
        let key = key?;
        if key.kind() != "regex" {
            return Some(self.entry(false, self.string(key)?.to_owned(), value));
        }
        let source = self.text(key.child_by_field_name("pattern")?);
        let flags = key.child_by_field_name("flags").map(|f| self.text(f));
        let prefix = match flags {
            None => "",
            Some("i") => "(?i)",
            Some(_) => return None,
        };
        Some(pattern(false, &source.replace("\\/", "/"), prefix, value))
    }

    /// The literal a `const` of one binding holds, when every other use of the name is as an
    /// alias table: nothing else in the file can change it.
    fn shared(&self, name: &str) -> Option<Node<'s>> {
        let literal = self.constant(name)?;
        let mut other = false;
        walk(self.root, &mut |n| {
            let used = match n.kind() {
                "identifier" => true,
                // `{ alias }` is a table, `{ other }` hands the constant on.
                "shorthand_property_identifier" => !ALIAS_KEYS.contains(&name),
                _ => false,
            };
            if !used || self.text(n) != name {
                return;
            }
            let table = |n: Node<'_>| {
                let up = std::iter::successors(n.parent(), |p| p.parent());
                let holder = up.into_iter().find(|p| {
                    !matches!(
                        p.kind(),
                        "ternary_expression"
                            | "parenthesized_expression"
                            | "as_expression"
                            | "satisfies_expression"
                    )
                });
                holder.is_some_and(|p| match p.kind() {
                    "variable_declarator" => p.child_by_field_name("name") == Some(n),
                    "pair" => p
                        .child_by_field_name("key")
                        .and_then(|k| self.key(k))
                        .is_some_and(|k| ALIAS_KEYS.contains(&k.as_str())),
                    _ => false,
                })
            };
            other |= !table(n);
        });
        (!other).then_some(literal)
    }

    fn table(&self, mapper: bool, value: Node<'_>, depth: usize, out: &mut Tables) {
        let value = peel(value);
        let mut hidden = false;
        let mut add = |entry: Option<Entry>| match entry {
            Some(e) => out.entries.push(e),
            None => out.open = true,
        };
        match value.kind() {
            "object" => {
                for item in children(value) {
                    // These names belong to other forms of a table.
                    let node = item.child_by_field_name("key");
                    let key = node.and_then(|k| self.key(k));
                    if matches!(key.as_deref(), Some("entries" | "find" | "replacement")) {
                        add(None);
                    }
                    // An escape in a key: its text is not the name.
                    hidden |= key.is_none() && node.is_some_and(|k| k.kind() == "string");
                    add(self.object_item(mapper, item));
                }
                out.hidden |= hidden;
            }
            "array" => children(value)
                .into_iter()
                .for_each(|item| add(self.array_item(item))),
            "ternary_expression" => {
                for arm in ["consequence", "alternative"] {
                    if let Some(v) = value.child_by_field_name(arm) {
                        self.table(mapper, v, depth, out);
                    }
                }
            }
            "identifier" | "shorthand_property_identifier" => {
                match self.shared(self.text(value)).filter(|_| depth < 3) {
                    Some(v) => self.table(mapper, v, depth + 1, out),
                    None => out.open = true,
                }
            }
            "undefined" | "null" | "true" | "false" | "string" | "number" => {}
            _ => out.open = true,
        }
    }

    /// Places outside a table's own definition that hold it: `x.alias`, `x['alias']`, or a
    /// variable of that name. Each may change it (`x.alias.y = ..`, `Object.assign(x.alias)`).
    /// The second answer is whether one is neither an import nor on the left of a plain
    /// assignment, whose key and table are read where they stand.
    fn mentioned(&self) -> (bool, bool) {
        let (mut any, mut handed) = (false, false);
        walk(self.root, &mut |n| {
            let named = |f: &str| {
                n.child_by_field_name(f).is_some_and(|k| {
                    let t = self.text(k);
                    ALIAS_KEYS.contains(&t.trim_matches(['\'', '"', '`']))
                })
            };
            let hit = match n.kind() {
                "member_expression" => named("property"),
                "subscript_expression" => named("index"),
                "identifier" => {
                    let parent = n.parent();
                    let held = parent.is_some_and(|p| {
                        p.kind() == "pair"
                            || (p.kind() == "call_expression"
                                && p.child_by_field_name("function") == Some(n))
                    });
                    let declared = parent.is_some_and(|p| {
                        p.kind() == "variable_declarator" || p.kind() == "import_clause"
                    });
                    ALIAS_KEYS.contains(&self.text(n)) && !held && !declared
                }
                _ => false,
            };
            any |= hit;
            let left = |n: Node<'_>| {
                n.parent().is_some_and(|p| {
                    p.kind() == "assignment_expression" && p.child_by_field_name("left") == Some(n)
                })
            };
            let entry = |p: &Node<'_>| p.child_by_field_name("object") == Some(n) && left(*p);
            handed |= hit
                && !left(n)
                && !n
                    .parent()
                    .is_some_and(|p| p.kind() == "import_specifier" || entry(&p));
        });
        (any, handed)
    }

    /// jest's `rootDir` as a value of `moduleNameMapper` takes it: the directory of the file, or
    /// the one readable `rootDir` that the object with the table sets itself. Unknown with
    /// `projects`, another mention of `rootDir`, a write through a computed name, or a spread
    /// that no own `rootDir` follows, unless it stands in a setting (`transform: { ...base }`).
    fn jest_root(&self) -> Option<String> {
        let (mut roots, mut spreads, mut unknown) = (Vec::new(), Vec::new(), false);
        let holds = |object: Node<'_>| {
            children(object).into_iter().any(|item| {
                let key = item.child_by_field_name("key").unwrap_or(item);
                self.key(key).as_deref() == Some("moduleNameMapper")
            })
        };
        walk(self.root, &mut |n| match n.kind() {
            "property_identifier"
            | "identifier"
            | "shorthand_property_identifier"
            | "shorthand_property_identifier_pattern"
            | "string" => match self.text(n).trim_matches(['\'', '"']) {
                "rootDir" => roots.push(n),
                "projects" => unknown = true,
                _ => {}
            },
            "spread_element" => {
                let object = n.parent().filter(|p| p.kind() == "object");
                let setting = |o: Node<'_>| {
                    std::iter::successors(o.parent(), |p| p.parent()).any(|p| p.kind() == "pair")
                };
                spreads.extend(object.filter(|o| holds(*o) || !setting(*o)).map(|o| (o, n)));
            }
            "assignment_expression" => {
                let index = n
                    .child_by_field_name("left")
                    .and_then(|l| l.child_by_field_name("index"));
                unknown |= index.is_some_and(|i| !matches!(i.kind(), "string" | "number"));
            }
            _ => {}
        });
        match roots[..] {
            _ if unknown => None,
            [] => spreads.is_empty().then(|| self.dir.to_owned()),
            [name] => {
                let pair = name.parent().filter(|p| p.kind() == "pair")?;
                let object = pair.parent().filter(|o| holds(*o))?;
                let before = |(o, s): &(Node<'_>, Node<'_>)| {
                    *o == object && s.start_byte() < pair.start_byte()
                };
                let v = pair.child_by_field_name("value")?;
                let literal = self.string(v).and_then(|s| norm(self.dir, s));
                let own = spreads.iter().all(before);
                own.then(|| literal.or_else(|| self.value(v, false, 0)))?
            }
            _ => None,
        }
    }

    /// The extensions a list of the file may name. A list that is not all strings may take one
    /// from anywhere in the file. Only listed ones count: `x.test.ts` beside `x.ts` is ordinary.
    fn alias_extensions(&self) -> BTreeSet<String> {
        let (mut out, mut unread) = (BTreeSet::new(), false);
        let strings = |root: Node<'_>, out: &mut BTreeSet<String>| {
            walk(root, &mut |n| {
                out.extend(self.string(n).and_then(extension));
            });
        };
        walk(self.root, &mut |n| {
            let key = match n.kind() {
                "pair" => n.child_by_field_name("key"),
                "member_expression" => n.child_by_field_name("property"),
                "shorthand_property_identifier" => Some(n),
                _ => None,
            };
            let named = key.and_then(|k| self.key(k));
            if !named.is_some_and(|k| ALIAS_EXTENSION_KEYS.contains(&k.as_str())) {
                return;
            }
            let list = n.child_by_field_name("value").map(peel);
            let list = list.filter(|v| {
                let plain = |i: &Node<'_>| self.string(*i).is_some_and(|s| s != "...");
                v.kind() == "array" && children(*v).iter().all(plain)
            });
            match list {
                Some(v) => strings(v, &mut out),
                None => unread = true,
            }
        });
        if unread {
            out.insert(".json".to_owned());
            strings(self.root, &mut out);
        }
        out
    }

    fn package_extensions(&self) -> Extensions {
        let mut out = Extensions::default();
        walk(self.root, &mut |n| {
            let name = match n.kind() {
                "string" => self.string(n).unwrap_or_default(),
                "string_fragment" if n.parent().is_some_and(|p| p.kind() == "template_string") => {
                    self.text(n)
                }
                kind if kind.ends_with("identifier")
                    || kind == "shorthand_property_identifier_pattern" =>
                {
                    self.text(n)
                }
                _ => return,
            };
            if !package_extension_key(name) {
                return;
            }
            match extension_value(n).and_then(|v| self.extension_items(v)) {
                Some(items) => out.read(
                    items
                        .into_iter()
                        .map(|item| configured_extension(name, item)),
                ),
                None => out.read(std::iter::once(None)),
            }
        });
        out
    }

    fn extension_items(&self, array: Node<'_>) -> Option<Vec<&'s str>> {
        if array.kind() != "array" {
            return None;
        }
        let mut cursor = array.walk();
        let mut items = Vec::new();
        let mut comma = false;
        for child in array.children(&mut cursor).filter(|c| !c.is_extra()) {
            match child.kind() {
                "[" | "]" => continue,
                "," if comma => (),
                "string" if !comma => items.push(self.string(child)?),
                _ => return None,
            }
            comma = !comma;
        }
        Some(items)
    }
}

const ALIAS_EXTENSION_KEYS: [&str; 2] = ["moduleFileExtensions", "extensions"];

fn package_extension_key(name: &str) -> bool {
    name == "resolveExtensions" || ALIAS_EXTENSION_KEYS.contains(&name)
}

/// The value of an ordinary property or a direct property assignment.
fn extension_value(key: Node<'_>) -> Option<Node<'_>> {
    let parent = key.parent()?;
    match parent.kind() {
        "pair"
            if parent.child_by_field_name("key") == Some(key)
                && matches!(key.kind(), "property_identifier" | "string") =>
        {
            parent.child_by_field_name("value")
        }
        "member_expression" if parent.child_by_field_name("property") == Some(key) => {
            let assignment = parent.parent()?;
            if assignment.kind() != "assignment_expression"
                || assignment.child_by_field_name("left") != Some(parent)
            {
                return None;
            }
            assignment.child_by_field_name("right")
        }
        _ => None,
    }
}

fn configured_extension(key: &str, text: &str) -> Option<String> {
    if key == "resolveExtensions" && !text.starts_with('.') {
        return None;
    }
    extension(text)
}

/// `text` as an extension with its dot; `None` for text no extension has.
fn extension(text: &str) -> Option<String> {
    let name = text.strip_prefix('.').unwrap_or(text);
    let plain = |part: &str| {
        !part.is_empty()
            && part
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "-_".contains(c))
    };
    name.split('.').all(plain).then(|| format!(".{name}"))
}

/// The tables of a script, given each place that holds one and its key.
pub(super) fn script<'s>(
    path: &'s str,
    source: &'s str,
    root: Node<'s>,
    found: &[(String, Node<'s>, Held)],
) -> Tables {
    let config_dir = dir(path);
    let mut reader = Reader {
        source,
        root,
        dir: config_dir,
        root_dir: None,
    };
    reader.root_dir = reader.jest_root();
    let (open, hidden) = reader.mentioned();
    let mut out = Tables {
        open,
        hidden,
        alias_extensions: reader.alias_extensions(),
        package_extensions: reader.package_extensions(),
        ..Tables::default()
    };
    for (kind, value, held) in found {
        let mut value = *value;
        out.open |= *held == Held::Assigned;
        if *held == Held::Called && value.kind() == "object" {
            // `alias({ entries })`: any other option may change what an entry names.
            let entries = match children(value)[..] {
                [one] => one
                    .child_by_field_name("key")
                    .filter(|k| reader.text(*k) == "entries")
                    .and_then(|_| one.child_by_field_name("value")),
                _ => None,
            };
            let Some(entries) = entries else {
                out.open = true;
                let shorthand = |c: &Node<'_>| c.kind() == "shorthand_property_identifier";
                out.hidden |= children(value)
                    .iter()
                    .any(|c| shorthand(c) && reader.text(*c) == "entries");
                continue;
            };
            value = entries;
        }
        reader.table(kind == "moduleNameMapper", value, 0, &mut out);
    }
    out
}

/// The tables of a JSON configuration: only `<rootDir>` values are read.
pub(super) fn json(config_dir: &str, value: &serde_json::Value) -> Tables {
    use serde_json::Value;
    fn walk<'v>(value: &'v Value, visit: &mut dyn FnMut(&'v str, &'v Value)) {
        match value {
            Value::Object(map) => map.iter().for_each(|(k, v)| {
                visit(k, v);
                walk(v, visit);
            }),
            Value::Array(a) => a.iter().for_each(|v| walk(v, visit)),
            _ => {}
        }
    }
    let (mut roots, mut projects, mut tables) = (Vec::new(), false, Vec::new());
    let mut out = Tables::default();
    walk(value, &mut |k, v| match k {
        "rootDir" => roots.push(v),
        "projects" => projects = true,
        k if package_extension_key(k) => {
            if ALIAS_EXTENSION_KEYS.contains(&k) {
                let list = v.as_array().into_iter().flatten();
                out.alias_extensions
                    .extend(list.filter_map(|e| extension(e.as_str()?)));
            }
            match v.as_array() {
                Some(list) => out
                    .package_extensions
                    .read(list.iter().map(|e| configured_extension(k, e.as_str()?))),
                None => out.package_extensions.read(std::iter::once(None)),
            }
        }
        k if ALIAS_KEYS.contains(&k) => tables.push((k == "moduleNameMapper", v)),
        _ => {}
    });
    let root = match roots[..] {
        _ if projects => None,
        [] => Some(config_dir.to_owned()),
        [Value::String(v)] => norm(config_dir, v),
        _ => None,
    };
    for (mapper, table) in tables {
        let Value::Object(table) = table else {
            out.open |= table.is_array();
            continue;
        };
        for (key, v) in table {
            let rest = v.as_str().and_then(|v| v.strip_prefix("<rootDir>/"));
            let value = rest.filter(|_| mapper);
            let value = value.and_then(|r| norm(root.as_deref()?, r));
            out.entries.push(if mapper {
                pattern(true, key, "", value)
            } else {
                Entry {
                    mapper,
                    key: Key::Name(key.clone()),
                    value,
                }
            });
        }
    }
    out
}
