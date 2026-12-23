//! Module aliases of bundlers, test runners and transpilers, read as text and never
//! executed (owner decision of 2026-12-22, option (b)): a configuration on the importer's
//! chain refuses a package specifier only when its text declares an alias entry naming the
//! package, or when it cannot be read or parsed.
//!
//! An alias table is the value of a key in [`ALIAS_KEYS`] (`resolve.alias`, jest's
//! `moduleNameMapper`, ...), a variable of such a name, or an assignment through one
//! (`config.resolve.alias.x = ..`). Its entries are string or identifier keys, `find`/`name`
//! members of an array entry, and regular expressions. Both arms of a conditional and a
//! spread are read the same way. Where a table is not a literal (a variable, a call), every
//! string, key and regular expression of that expression, and of the variables and functions
//! of the file it names, is a candidate entry, and the file counts as computed
//! (`bundler_computed_alias`): an entry whose name the text does not spell there is a known
//! limit, counted and not refused. The rest of the file (loader tests, chunk names, plugin
//! options) declares no alias. Not read (known limits; the class is open): aliases a plugin or
//! an imported file adds; mappings that match a relative specifier; `resolve.modules` and
//! babel's `root`; `Object.assign` onto a table, webpack-chain `.set`/`.merge`, `.push`/`.unshift`
//! onto an array table, `addWebpackAlias` and `mix.alias` (certificate A refuses a file that
//! hands a table on in such a way, `values::Tables::hidden`); a config that is
//! not above the importer; and files of other names (`webpack.common.js`, `webpack.mix.js`,
//! `vue.config.*`, `quasar.config.*`, `.umirc.*`, `gatsby-node.js`, `.storybook/main.*`).
pub(super) mod alias;
mod values;

use super::manifest::{join, RouteInventory};
use crate::languages::Language;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;
use tree_sitter::Node;

const STEMS: [&str; 22] = [
    "webpack.config",
    "vite.config",
    "vitest.config",
    "next.config",
    "rollup.config",
    "rolldown.config",
    "rspack.config",
    "rsbuild.config",
    "craco.config",
    "config-overrides",
    "babel.config",
    "metro.config",
    "nuxt.config",
    "svelte.config",
    "astro.config",
    "remix.config",
    "docusaurus.config",
    "jest.config",
    "esbuild.config",
    "tsup.config",
    "tsdown.config",
    "electron.vite.config",
];
const EXTS: [&str; 7] = [".js", ".cjs", ".mjs", ".ts", ".cts", ".mts", ".json"];
const FILES: [&str; 5] = [
    ".babelrc",
    ".babelrc.js",
    ".babelrc.cjs",
    ".babelrc.json",
    ".parcelrc",
];
/// Keys whose value is an alias table.
const ALIAS_KEYS: [&str; 6] = [
    "alias",
    "moduleNameMapper",
    "resolveAlias",
    "extraNodeModules",
    "fallback",
    "_moduleAliases",
];

pub(super) fn config_name(name: &str) -> bool {
    FILES.contains(&name)
        || STEMS.iter().any(|stem| {
            name.strip_prefix(stem)
                .is_some_and(|ext| EXTS.contains(&ext))
        })
}

/// Whether the string key `name` is a regular expression for babel's module-resolver (it
/// starts with `^` or ends in `$`) and matches `spec`, or cannot be read.
fn regex_name(name: &str, spec: &str) -> bool {
    (name.starts_with('^') || name.ends_with('$'))
        && regex::Regex::new(name).map_or(true, |p| p.is_match(spec))
}

/// The alias entries one configuration spells.
#[derive(Debug, Default)]
pub(super) struct Table {
    /// Names, and names with one `*`; webpack's trailing `$` marks an exact name.
    names: BTreeSet<String>,
    /// Regular expression sources (`None`: one this crate cannot read, which may match).
    patterns: Vec<Option<regex::Regex>>,
    /// Some entry's name is not spelled in the text.
    computed: bool,
    unread: bool,
    /// The tables as certificate A reads them (`bundler/values.rs`).
    tables: values::Tables,
}

impl Table {
    fn unread() -> Self {
        Self {
            unread: true,
            ..Self::default()
        }
    }

    fn pattern(&mut self, source: &str) {
        self.patterns.push(regex::Regex::new(source).ok());
    }

    /// A key of the table `kind`: jest spells regular expressions.
    fn key(&mut self, kind: &str, key: &str) {
        if kind == "moduleNameMapper" {
            self.pattern(key);
        } else {
            self.names.insert(key.to_owned());
        }
    }

    fn claims(&self, spec: &str) -> bool {
        self.names.iter().any(|n| {
            if n.starts_with('^') && regex_name(n, spec) {
                return true;
            }
            if let Some(exact) = n.strip_suffix('$') {
                return spec == exact;
            }
            match n.split_once('*') {
                Some((pre, post)) => {
                    !pre.is_empty()
                        && spec.len() >= pre.len() + post.len()
                        && spec.starts_with(pre)
                        && spec.ends_with(post)
                }
                None => {
                    !n.is_empty()
                        && spec
                            .strip_prefix(n.as_str())
                            .is_some_and(|r| r.is_empty() || r.starts_with('/') || n.ends_with('/'))
                }
            }
        }) || self
            .patterns
            .iter()
            .any(|p| p.as_ref().is_none_or(|p| p.is_match(spec)))
    }

    fn json(&mut self, value: &serde_json::Value) {
        match value {
            serde_json::Value::Object(map) => {
                for (k, v) in map {
                    match v {
                        serde_json::Value::Object(table) if ALIAS_KEYS.contains(&k.as_str()) => {
                            for key in table.keys() {
                                self.key(k, key);
                            }
                        }
                        // babel's list of tables.
                        serde_json::Value::Array(tables) if ALIAS_KEYS.contains(&k.as_str()) => {
                            let tables = tables.iter().filter_map(|t| t.as_object());
                            tables
                                .flat_map(|t| t.keys())
                                .for_each(|key| self.key(k, key));
                        }
                        _ => self.json(v),
                    }
                }
            }
            serde_json::Value::Array(a) => a.iter().for_each(|v| self.json(v)),
            _ => {}
        }
    }
}

struct Script<'s> {
    source: &'s str,
    table: Table,
    root: Node<'s>,
    /// Variables and functions already read for a table that is not a literal.
    followed: BTreeSet<&'s str>,
    /// Every table as `(key, value, how the text holds it)`.
    found: Vec<(String, Node<'s>, values::Held)>,
}

impl<'s> Script<'s> {
    fn text(&self, n: Node<'_>) -> &'s str {
        &self.source[n.byte_range()]
    }

    /// A key or string literal: `None` for a computed key or an escaped string.
    fn name(&self, n: Node<'_>) -> Option<&'s str> {
        match n.kind() {
            "property_identifier" | "identifier" | "shorthand_property_identifier" => {
                Some(self.text(n))
            }
            "string" => {
                let t = self.text(n);
                (!t.contains('\\')).then(|| &t[1..t.len() - 1])
            }
            "template_string" => {
                let t = self.text(n);
                (!t.contains(['\\', '$'])).then(|| &t[1..t.len() - 1])
            }
            "computed_property_name" => {
                let inner = n.named_child(0)?;
                matches!(inner.kind(), "string" | "template_string")
                    .then(|| self.name(inner))
                    .flatten()
            }
            _ => None,
        }
    }

    fn add_key(&mut self, kind: &str, key: Option<Node<'_>>) {
        match key.and_then(|k| self.key_text(k)) {
            Some(k) => self.table.key(kind, &k),
            None => self.table.computed = true,
        }
    }

    /// A key's text; jest writes regular expressions with doubled backslashes.
    fn key_text(&self, k: Node<'_>) -> Option<String> {
        if k.kind() == "string" {
            let t = self.text(k);
            return Some(t[1..t.len() - 1].replace("\\\\", "\\"));
        }
        self.name(k).map(str::to_owned)
    }

    fn regex(&mut self, n: Node<'_>) {
        let source = n.child_by_field_name("pattern").map(|p| self.text(p));
        let flags = n.child_by_field_name("flags").map_or("", |f| self.text(f));
        let prefix = if flags.contains('i') { "(?i)" } else { "" };
        match source {
            Some(s) => self
                .table
                .pattern(&format!("{prefix}{}", s.replace("\\/", "/"))),
            None => self.table.patterns.push(None),
        }
    }

    /// The table `value` held by a key or variable named `kind`.
    fn region(&mut self, kind: &str, value: Node<'_>) {
        let mut cursor = value.walk();
        match value.kind() {
            "parenthesized_expression" | "as_expression" | "satisfies_expression" => {
                if let Some(inner) = value.named_child(0) {
                    self.region(kind, inner);
                }
            }
            "undefined" | "null" | "true" | "false" | "string" | "number" => {}
            "shorthand_property_identifier" => self.loose_name(value),
            "object" => {
                for entry in value.named_children(&mut cursor) {
                    match entry.kind() {
                        "pair" => {
                            let key = entry.child_by_field_name("key");
                            let entries = key.and_then(|k| self.name(k)) == Some("entries");
                            match entry.child_by_field_name("value") {
                                Some(v) if entries => self.region(kind, v),
                                _ => {}
                            }
                            self.add_key(kind, key);
                        }
                        "method_definition" => {
                            self.add_key(kind, entry.child_by_field_name("name"))
                        }
                        "shorthand_property_identifier" => self.add_key(kind, Some(entry)),
                        "spread_element" => {
                            if let Some(inner) = entry.named_child(0) {
                                self.region(kind, inner);
                            }
                        }
                        _ => {}
                    }
                }
            }
            "array" => {
                for entry in value.named_children(&mut cursor) {
                    if entry.kind() != "comment" {
                        self.entry(kind, entry);
                    }
                }
            }
            "ternary_expression" => {
                for arm in ["consequence", "alternative"] {
                    if let Some(v) = value.child_by_field_name(arm) {
                        self.region(kind, v);
                    }
                }
            }
            _ => self.loose(kind, value),
        }
    }

    /// One `{ find, replacement }` or `{ name, alias }` entry of an array table.
    fn entry(&mut self, kind: &str, entry: Node<'_>) {
        let mut cursor = entry.walk();
        let mut found = false;
        if entry.kind() == "object" {
            for pair in entry.named_children(&mut cursor) {
                let key = pair.child_by_field_name("key").and_then(|k| self.name(k));
                if !matches!(key, Some("find" | "name")) {
                    continue;
                }
                match pair.child_by_field_name("value") {
                    Some(v) if v.kind() == "regex" => {
                        self.regex(v);
                        found = true;
                    }
                    Some(v) if v.kind() == "string" => {
                        self.add_key("alias", Some(v));
                        found = true;
                    }
                    _ => {}
                }
            }
        }
        if !found {
            self.loose(kind, entry);
        }
    }

    /// The alias table an assignment target goes through: `(table key, entry key)`.
    fn target<'t>(&self, left: Node<'t>) -> Option<(&'s str, Option<Node<'t>>)> {
        let key = match left.kind() {
            "identifier" => {
                let name = self.text(left);
                return ALIAS_KEYS.contains(&name).then_some((name, None));
            }
            "member_expression" => left.child_by_field_name("property")?,
            "subscript_expression" => left.child_by_field_name("index")?,
            _ => return None,
        };
        let alias = |n: Node<'_>| self.name(n).filter(|k| ALIAS_KEYS.contains(k));
        if left.kind() == "member_expression" || key.kind() == "string" {
            if let Some(k) = alias(key) {
                return Some((k, None));
            }
        }
        let object = left.child_by_field_name("object")?;
        let holder = match object.kind() {
            "member_expression" => alias(object.child_by_field_name("property")?),
            "subscript_expression" => alias(object.child_by_field_name("index")?),
            "identifier" => alias(object),
            _ => None,
        };
        holder.map(|k| (k, Some(key)))
    }

    fn visit(&mut self, root: Node<'s>) {
        let mut pending = vec![root];
        while let Some(n) = pending.pop() {
            match n.kind() {
                "pair" => {
                    let key = n.child_by_field_name("key").and_then(|k| self.name(k));
                    if let (Some(k), Some(v)) = (key, n.child_by_field_name("value")) {
                        if ALIAS_KEYS.contains(&k) {
                            self.found.push((k.to_owned(), v, values::Held::Value));
                            self.region(k, v);
                        }
                    }
                }
                "shorthand_property_identifier" => {
                    let k = self.text(n);
                    if ALIAS_KEYS.contains(&k) {
                        self.found.push((k.to_owned(), n, values::Held::Value));
                        self.region(k, n);
                    }
                }
                "variable_declarator" => {
                    let name = n.child_by_field_name("name").and_then(|k| self.name(k));
                    if let (Some(k), Some(v)) = (name, n.child_by_field_name("value")) {
                        if ALIAS_KEYS.contains(&k) {
                            self.found.push((k.to_owned(), v, values::Held::Value));
                            self.region(k, v);
                        }
                    }
                }
                "call_expression" => {
                    let callee = n.child_by_field_name("function").and_then(|f| self.name(f));
                    let args = n.child_by_field_name("arguments");
                    if let (Some("alias"), Some(first)) =
                        (callee, args.and_then(|a| a.named_child(0)))
                    {
                        self.found
                            .push(("alias".to_owned(), first, values::Held::Called));
                        self.region("alias", first);
                    }
                }
                "assignment_expression" => {
                    let left = n.child_by_field_name("left");
                    let right = n.child_by_field_name("right");
                    if let (Some(left), Some(right)) = (left, right) {
                        match self.target(left) {
                            Some((kind, None)) => {
                                self.found
                                    .push((kind.to_owned(), right, values::Held::Assigned));
                                self.region(kind, right);
                            }
                            // `alias[name] = ..`: a variable index spells no name.
                            Some((_, Some(key))) if key.kind() == "identifier" => {
                                self.table.computed = true;
                            }
                            Some((kind, Some(key))) => self.add_key(kind, Some(key)),
                            None => {}
                        }
                    }
                }
                _ => {}
            }
            let mut cursor = n.walk();
            pending.extend(n.named_children(&mut cursor));
        }
    }

    /// `{ alias }`: the variable's own declaration is read where it stands; without one (an
    /// import, a parameter) the table is not in the text.
    fn loose_name(&mut self, name: Node<'_>) {
        self.table.computed |= self.declared(self.text(name)).is_empty();
    }

    /// A table, or an entry of one, that is not a literal: every string, key and regular
    /// expression of the expression, and of the variables and functions of the file it names.
    fn loose(&mut self, kind: &str, value: Node<'_>) {
        self.table.computed = true;
        let mut pending = vec![value];
        while let Some(n) = pending.pop() {
            match n.kind() {
                "regex" => self.regex(n),
                "string" | "property_identifier" | "shorthand_property_identifier" => {
                    if let Some(k) = self.key_text(n) {
                        if kind == "moduleNameMapper" && regex::Regex::new(&k).is_ok() {
                            self.table.pattern(&k);
                        }
                        self.table.names.insert(k);
                    }
                }
                "identifier" => {
                    let name = self.text(n);
                    if self.followed.insert(name) {
                        pending.extend(self.declared(name));
                    }
                    continue;
                }
                // `config.resolve.alias` is a table read where it is written.
                "member_expression"
                    if n.child_by_field_name("property")
                        .and_then(|p| self.name(p))
                        .is_some_and(|k| ALIAS_KEYS.contains(&k)) =>
                {
                    continue
                }
                "member_expression" => {
                    pending.extend(n.child_by_field_name("object"));
                    continue;
                }
                // What a file requires is not what it aliases.
                "call_expression"
                    if n.child_by_field_name("function")
                        .is_some_and(|f| self.text(f) == "require") =>
                {
                    continue
                }
                _ => {}
            }
            let mut cursor = n.walk();
            pending.extend(n.named_children(&mut cursor));
        }
    }

    /// The initializers and function bodies the file declares under `name`.
    fn declared(&self, name: &str) -> Vec<Node<'s>> {
        let (mut found, mut pending) = (Vec::new(), vec![self.root]);
        while let Some(n) = pending.pop() {
            let value = match n.kind() {
                "variable_declarator" => n.child_by_field_name("value"),
                "function_declaration" => n.child_by_field_name("body"),
                _ => None,
            };
            let named = n
                .child_by_field_name("name")
                .is_some_and(|k| k.kind() == "identifier" && self.text(k) == name);
            found.extend(value.filter(|_| named));
            let mut cursor = n.walk();
            pending.extend(n.named_children(&mut cursor));
        }
        found
    }
}

fn read(path: &str, bytes: Option<&[u8]>) -> Table {
    let Some(bytes) = bytes else {
        return Table::unread();
    };
    let language = match path.rsplit('.').next() {
        Some("ts" | "mts" | "cts") => Language::TypeScript,
        Some("js" | "mjs" | "cjs") => Language::JavaScript,
        _ => {
            let Some(v) = super::super::paths_syntax::jsonc(bytes) else {
                return Table::unread();
            };
            let mut table = Table::default();
            table.json(&v);
            table.tables = values::json(super::super::paths_syntax::dir(path), &v);
            return table;
        }
    };
    let Ok(source) = std::str::from_utf8(bytes) else {
        return Table::unread();
    };
    match crate::ast::ParsedFile::parse(path, source, language) {
        Ok(file) if file.parse_error_count == 0 => {
            let mut script = Script {
                source,
                table: Table::default(),
                root: file.tree.root_node(),
                followed: BTreeSet::new(),
                found: Vec::new(),
            };
            script.visit(file.tree.root_node());
            let root = file.tree.root_node();
            script.table.tables = values::script(path, source, root, &script.found);
            script.table
        }
        _ => Table::unread(),
    }
}

/// What the configurations on an importer's chain say of a specifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Verdict {
    Alias,
    Unread,
    /// No entry names it; `computed` when some entry's name is not spelled.
    Silent {
        computed: bool,
    },
}

/// The directory of `importer` and each one above it.
fn above(importer: &str) -> impl Iterator<Item = &str> {
    let dir = super::super::paths_syntax::dir;
    std::iter::successors(Some(dir(importer)), move |d| {
        (!d.is_empty()).then(|| dir(d))
    })
}

pub(super) struct Bundlers<'a> {
    inv: &'a RouteInventory,
    by_dir: BTreeMap<&'a str, Vec<&'a str>>,
    memo: RefCell<BTreeMap<String, Rc<Table>>>,
    /// The directories whose tables map `(specifier, answer)` to another file.
    others: RefCell<BTreeMap<(String, String), Vec<String>>>,
}

impl<'a> Bundlers<'a> {
    pub(super) fn new(inv: &'a RouteInventory) -> Self {
        let mut by_dir: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for p in inv.bundler.keys() {
            by_dir
                .entry(super::super::paths_syntax::dir(p))
                .or_default()
                .push(p);
        }
        Self {
            inv,
            by_dir,
            memo: RefCell::default(),
            others: RefCell::default(),
        }
    }

    fn table(&self, path: &str, make: impl FnOnce() -> Table) -> Rc<Table> {
        if let Some(t) = self.memo.borrow().get(path) {
            return t.clone();
        }
        let t = Rc::new(make());
        self.memo.borrow_mut().insert(path.to_owned(), t.clone());
        t
    }

    /// The tables of the configurations in directory `d`, its `package.json` included.
    fn tables_in(&self, d: &str) -> Vec<Rc<Table>> {
        let mut tables: Vec<Rc<Table>> = Vec::new();
        for path in self.by_dir.get(d).into_iter().flatten() {
            tables.push(self.table(path, || {
                read(path, self.inv.bundler.get(*path).and_then(Option::as_deref))
            }));
        }
        if let Some(pkg) = self.inv.pkg(d) {
            tables.push(self.table(&join(d, "package.json"), || {
                let mut t = Table::default();
                let keys = ["alias", "_moduleAliases", "jest", "babel"];
                let map: serde_json::Map<_, _> = keys
                    .iter()
                    .filter_map(|k| Some(((*k).to_owned(), pkg.get(*k)?.clone())))
                    .collect();
                let map = serde_json::Value::Object(map);
                t.json(&map);
                t.tables = values::json(d, &map);
                t
            }));
        }
        tables
    }

    /// The tables of the configurations in the importer's directory and above it.
    fn tables_above(&self, importer: &str) -> Vec<Rc<Table>> {
        above(importer).flat_map(|d| self.tables_in(d)).collect()
    }

    pub(super) fn verdict(&self, importer: &str, spec: &str) -> Verdict {
        let (mut unread, mut computed) = (false, false);
        for t in self.tables_above(importer) {
            if t.claims(spec) {
                return Verdict::Alias;
            }
            unread |= t.unread;
            computed |= t.computed;
        }
        if unread {
            Verdict::Unread
        } else {
            Verdict::Silent { computed }
        }
    }
}
