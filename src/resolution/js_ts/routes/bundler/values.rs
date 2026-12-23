//! The literal alias tables of a bundler or test-runner configuration, with the path each entry
//! names. A value is read by the closed list of [`Reader::value`]; nothing is executed.
use super::super::super::paths_syntax::{dir, norm};
use super::ALIAS_KEYS;
use tree_sitter::Node;

#[derive(Debug)]
pub(super) enum Key {
    /// A name with webpack's `$` and one-star forms.
    Name(String),
    Pattern(regex::Regex),
}

#[derive(Debug)]
pub(super) enum Item {
    /// A spread, a computed key, or an entry whose key was not read.
    Open,
    /// The value is a repository-relative path, `$1` and `*` unexpanded.
    Entry(Key, Option<String>),
}

/// One literal alias table, in source order.
#[derive(Debug)]
pub(super) struct Literal {
    /// jest's `moduleNameMapper`: the value replaces the whole specifier.
    pub(super) mapper: bool,
    /// A later item can replace an earlier one (an object, not an array).
    pub(super) object: bool,
    /// The order of the entries was read (not in JSON, whose maps are kept sorted).
    pub(super) ordered: bool,
    /// The assignment that made the table, which is no change of it.
    pub(super) own: usize,
    pub(super) items: Vec<Item>,
}

struct Reader<'s> {
    source: &'s str,
    root: Node<'s>,
    /// The directory of the configuration.
    dir: &'s str,
    /// jest's `rootDir`, `None` when the file sets one that was not read.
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

/// Whether the identifier `n` declares or writes its name.
fn binds(n: Node<'_>) -> bool {
    let Some(parent) = n.parent() else {
        return false;
    };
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
            if identifier && self.text(n) == name && binds(n) {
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
            let mut up = n.parent();
            while let Some(p) = up {
                if p.kind() == "import_statement" {
                    return p
                        .child_by_field_name("source")
                        .and_then(|s| self.string(s))
                        .is_some_and(|m| modules.contains(&m));
                }
                up = p.parent();
            }
            false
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
                let [one] = self.bindings(self.text(callee))[..] else {
                    return false;
                };
                let Some(parent) = one.parent() else {
                    return false;
                };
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
                let field = |f| callee.child_by_field_name(f);
                let (Some(object), Some(property)) = (field("object"), field("property")) else {
                    return false;
                };
                if self.text(property) != name {
                    return false;
                }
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
            && self.bindings("URL").is_empty();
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

    fn entry_key(&self, mapper: bool, key: String) -> Option<Key> {
        if mapper {
            regex::Regex::new(&key).ok().map(Key::Pattern)
        } else {
            Some(Key::Name(key))
        }
    }

    fn object_item(&self, mapper: bool, entry: Node<'_>) -> Item {
        let (key, value) = match entry.kind() {
            "pair" => (
                entry.child_by_field_name("key"),
                entry.child_by_field_name("value"),
            ),
            "method_definition" => (entry.child_by_field_name("name"), None),
            "shorthand_property_identifier" => {
                let name = self.text(entry);
                let value = self.constant(name);
                let value = value.and_then(|v| self.value(v, mapper, 1));
                return self
                    .key(entry)
                    .and_then(|k| self.entry_key(mapper, k))
                    .map_or(Item::Open, |k| Item::Entry(k, value));
            }
            _ => return Item::Open,
        };
        key.and_then(|k| self.key(k))
            .and_then(|k| self.entry_key(mapper, k))
            .map_or(Item::Open, |k| {
                Item::Entry(k, value.and_then(|v| self.value(v, mapper, 0)))
            })
    }

    /// `{ find, replacement }` (vite, rollup) or `{ name, alias, onlyModule }` (webpack).
    fn array_item(&self, entry: Node<'_>) -> Item {
        let entry = peel(entry);
        if entry.kind() != "object" {
            return Item::Open;
        }
        let (mut key, mut value, mut known) = (None, None, true);
        for pair in children(entry) {
            let name = pair.child_by_field_name("key").and_then(|k| self.key(k));
            let v = pair.child_by_field_name("value");
            match (name.as_deref(), v) {
                (Some("find" | "name"), Some(v)) if key.is_none() => key = Some(peel(v)),
                (Some("replacement" | "alias"), Some(v)) if value.is_none() => value = Some(v),
                _ => known = false, // a custom resolver, `onlyModule`, a spread
            }
        }
        let Some(key) = key else {
            return Item::Open;
        };
        let read = if key.kind() == "regex" {
            self.regex(key).map(Key::Pattern)
        } else {
            self.string(key).map(|k| Key::Name(k.to_owned()))
        };
        let value = value
            .filter(|_| known)
            .and_then(|v| self.value(v, false, 0));
        read.map_or(Item::Open, |k| Item::Entry(k, value))
    }

    fn regex(&self, n: Node<'_>) -> Option<regex::Regex> {
        let source = self
            .text(n.child_by_field_name("pattern")?)
            .replace("\\/", "/");
        let flags = n.child_by_field_name("flags").map_or("", |f| self.text(f));
        let prefix = match flags {
            "" => "",
            "i" => "(?i)",
            _ => return None,
        };
        regex::Regex::new(&format!("{prefix}{source}")).ok()
    }

    fn tables(&self, kind: &str, value: Node<'_>, own: usize, out: &mut Vec<Literal>) {
        let value = peel(value);
        let mapper = kind == "moduleNameMapper";
        let object = value.kind() == "object";
        let items = match value.kind() {
            "object" => {
                let entries = children(value).into_iter().find(|p| {
                    p.kind() == "pair"
                        && p.child_by_field_name("key").and_then(|k| self.key(k))
                            == Some("entries".to_owned())
                });
                if let Some(v) = entries.and_then(|p| p.child_by_field_name("value")) {
                    return self.tables(kind, v, own, out);
                }
                children(value)
                    .into_iter()
                    .map(|e| self.object_item(mapper, e))
                    .collect()
            }
            "array" => children(value)
                .into_iter()
                .map(|e| self.array_item(e))
                .collect(),
            "ternary_expression" => {
                for arm in ["consequence", "alternative"] {
                    if let Some(v) = value.child_by_field_name(arm) {
                        self.tables(kind, v, own, out);
                    }
                }
                return;
            }
            _ => return,
        };
        out.push(Literal {
            mapper,
            object,
            ordered: true,
            own,
            items,
        });
    }

    /// Places outside a table's own definition that hold it: `x.alias`, `x['alias']`, or a
    /// variable of that name. Each may change it (`x.alias.y = ..`, `Object.assign(x.alias)`).
    fn mentions(&self) -> usize {
        let mut count = 0;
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
            count += usize::from(hit);
        });
        count
    }
}

/// The literal tables of a script, given every `(table key, value, made by an assignment)`,
/// and how often the file holds a table elsewhere.
pub(super) fn script<'s>(
    path: &'s str,
    source: &'s str,
    root: Node<'s>,
    found: &[(String, Node<'s>, bool)],
) -> (Vec<Literal>, usize) {
    let config_dir = dir(path);
    let mut reader = Reader {
        source,
        root,
        dir: config_dir,
        root_dir: Some(config_dir.to_owned()),
    };
    let mut roots = Vec::new();
    walk(root, &mut |n| {
        let key = |f: &str| {
            n.child_by_field_name(f)
                .is_some_and(|k| reader.text(k).trim_matches(['\'', '"']) == "rootDir")
        };
        match n.kind() {
            "pair" if key("key") => roots.push(n.child_by_field_name("value")),
            "member_expression" if key("property") => roots.push(None),
            "shorthand_property_identifier" if reader.text(n) == "rootDir" => roots.push(None),
            _ => {}
        }
    });
    reader.root_dir = match roots[..] {
        [] => reader.root_dir,
        [Some(v)] => reader
            .string(v)
            .and_then(|s| norm(config_dir, s))
            .or_else(|| reader.value(v, false, 0)),
        _ => None,
    };
    let mut out = Vec::new();
    for (kind, value, assigned) in found {
        reader.tables(kind, *value, usize::from(*assigned), &mut out);
    }
    (out, reader.mentions())
}

/// The tables of a JSON configuration: only `<rootDir>` values are read.
pub(super) fn json(config_dir: &str, value: &serde_json::Value, out: &mut Vec<Literal>) {
    fn visit(root: Option<&str>, value: &serde_json::Value, out: &mut Vec<Literal>) {
        use serde_json::Value;
        match value {
            Value::Object(map) => {
                for (k, v) in map {
                    let Value::Object(table) = v else {
                        visit(root, v, out);
                        continue;
                    };
                    if !ALIAS_KEYS.contains(&k.as_str()) {
                        visit(root, v, out);
                        continue;
                    }
                    let mapper = k == "moduleNameMapper";
                    let items = table.iter().map(|(key, v)| {
                        let rest = v.as_str().and_then(|v| v.strip_prefix("<rootDir>/"));
                        let value = rest.filter(|_| mapper).and_then(|r| norm(root?, r));
                        let key = if mapper {
                            regex::Regex::new(key).ok().map(Key::Pattern)
                        } else {
                            Some(Key::Name(key.clone()))
                        };
                        key.map_or(Item::Open, |k| Item::Entry(k, value))
                    });
                    out.push(Literal {
                        mapper,
                        object: true,
                        ordered: false,
                        own: 0,
                        items: items.collect(),
                    });
                }
            }
            Value::Array(a) => a.iter().for_each(|v| visit(root, v, out)),
            _ => {}
        }
    }
    let set = |v: &serde_json::Value| v.get("rootDir").cloned();
    let root = match set(value).or_else(|| set(value.get("jest")?)) {
        None => Some(config_dir.to_owned()),
        Some(v) => v.as_str().and_then(|v| norm(config_dir, v)),
    };
    visit(root.as_deref(), value, out);
}
