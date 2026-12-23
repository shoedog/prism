//! The classes above a Python class (#1133 step 2). A base is looked up by its last name in the
//! header, so a class of the same name elsewhere counts too: the answer is only used to keep a
//! guess. It is also followed to the class it is imported or assigned from: `import Base as Core`,
//! `Core = Base` and a module that hands `Base` on under another name all give `Base`. A name that
//! does not lead to a class that was read stays as a name. A base that is computed, bound by a
//! formal or handed on by a module of the repository in a way not read here can be any class; one
//! from a package outside the repository can not.

use crate::ast::ParsedFile;
use crate::languages::Language;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;
use tree_sitter::Node;

/// What a file binds a name to, whatever the scope.
enum Bound<'a> {
    Class,
    /// `from module import name`.
    Member(&'a str, &'a str),
    Module(&'a str),
    Value(Node<'a>),
    Unknown,
}

/// The module that an import or a dotted name spells.
struct Place {
    path: String,
    /// The path is the one in the repository; else its end, as the import root is not known.
    whole: bool,
}

impl Place {
    /// `module` as `file` spells it in an import.
    fn imported(file: &str, module: &str) -> Place {
        let name = module.trim_start_matches('.');
        let dots = module.len() - name.len();
        let name = name.replace('.', "/");
        if dots == 0 {
            return Place {
                path: name,
                whole: false,
            };
        }
        let mut folder = file;
        for _ in 0..dots {
            folder = folder.rsplit_once('/').map_or("", |(folder, _)| folder);
        }
        Place {
            path: folder.to_string(),
            whole: true,
        }
        .inner(&name)
    }

    /// The module `name` below this one.
    fn inner(&self, name: &str) -> Place {
        let between = match self.path.is_empty() || name.is_empty() {
            true => "",
            false => "/",
        };
        Place {
            path: format!("{}{between}{name}", self.path),
            whole: self.whole,
        }
    }
}

#[derive(Default)]
struct Names<'a> {
    bound: BTreeMap<&'a str, Vec<Bound<'a>>>,
    /// The modules of `from module import *`.
    stars: Vec<&'a str>,
    /// The module has a `__getattr__`.
    computed: bool,
}

struct Module<'a> {
    parsed: &'a ParsedFile,
    names: Rc<Names<'a>>,
}

pub(super) struct Lineage<'a> {
    files: &'a BTreeMap<String, ParsedFile>,
    classes: BTreeMap<&'a str, Vec<(&'a str, Node<'a>)>>,
    /// Python files by the last part of their module name.
    modules: BTreeMap<&'a str, Vec<&'a str>>,
    names: RefCell<BTreeMap<&'a str, Rc<Names<'a>>>>,
    /// By file and start of the class.
    above: RefCell<BTreeMap<(String, usize), Rc<Above<'a>>>>,
}

/// The classes above one.
#[derive(Default)]
pub(super) struct Above<'a> {
    /// The names in the headers, followed through all namesakes.
    spelled: BTreeSet<&'a str>,
    bases: Bases<'a>,
    /// The class names `Protocol` as a base.
    pub(super) is_protocol: bool,
}

/// What names in class headers stand for.
#[derive(Default)]
struct Bases<'a> {
    /// Classes by file and name.
    known: BTreeSet<(&'a str, &'a str)>,
    /// Names whose file is not known.
    named: BTreeSet<&'a str>,
    /// Some base is not known.
    open: bool,
}

impl Above<'_> {
    /// Whether the class `name` of `file` can be above.
    pub(super) fn can_be(&self, file: &str, name: &str) -> bool {
        self.bases.open
            || self.spelled.contains(name)
            || self.bases.named.contains(name)
            || self.bases.known.contains(&(file, name))
    }
}

#[derive(Default)]
struct Search<'a> {
    bases: Bases<'a>,
    /// File and name of what has been looked up; `true` as long as the answer is not there.
    seen: BTreeMap<(&'a str, &'a str), bool>,
}

impl<'a> Lineage<'a> {
    pub(super) fn new(files: &'a BTreeMap<String, ParsedFile>) -> Self {
        let mut lineage = Lineage {
            files,
            classes: BTreeMap::new(),
            modules: BTreeMap::new(),
            names: RefCell::default(),
            above: RefCell::default(),
        };
        for (path, parsed) in files {
            if parsed.language != Language::Python {
                continue;
            }
            let stem = module_path(path).rsplit('/').next().unwrap_or_default();
            lineage.modules.entry(stem).or_default().push(path);
            statements(parsed.tree.root_node(), &mut |node| {
                if node.kind() == "class_definition" {
                    if let Some(name) = node.child_by_field_name("name") {
                        let named = lineage.classes.entry(parsed.node_text(&name));
                        named.or_default().push((path, node));
                    }
                }
            });
        }
        lineage
    }

    /// The classes above the class `name` that starts at `start` in `file`.
    pub(super) fn above(&self, file: &str, start: usize, name: &str) -> Rc<Above<'a>> {
        let key = (file.to_string(), start);
        if let Some(above) = self.above.borrow().get(&key) {
            return above.clone();
        }
        let called = |name: &str| self.classes.get(name).into_iter().flatten().copied();
        let mut above = Above::default();
        let mut pending = vec![name];
        while let Some(name) = pending.pop() {
            for (path, node) in called(name) {
                for base in base_names(&self.files[path], node) {
                    if above.spelled.insert(base) {
                        pending.push(base);
                    }
                }
            }
        }
        let mut pending: Vec<_> = called(name)
            .filter(|(path, node)| (*path, node.start_byte()) == (file, start))
            .collect();
        above.bases.open = pending.is_empty();
        let mut seen = BTreeSet::new();
        while let Some((path, node)) = pending.pop() {
            let bases = self.bases(path, node);
            if seen.is_empty() {
                let mut names = bases.known.iter().map(|(_, name)| name);
                above.is_protocol =
                    bases.named.contains("Protocol") || names.any(|name| *name == "Protocol");
            }
            if seen.insert((path, node.start_byte())) {
                for (file, name) in &bases.known {
                    pending.extend(called(name).filter(|(path, _)| path == file));
                }
                pending.extend(bases.named.iter().flat_map(|name| called(name)));
                above.bases.open |= bases.open;
                above.bases.known.extend(bases.known);
                above.bases.named.extend(bases.named);
            }
        }
        let above = Rc::new(above);
        self.above.borrow_mut().insert(key, above.clone());
        above
    }

    fn bases(&self, path: &'a str, class: Node<'a>) -> Bases<'a> {
        let mut found = Search::default();
        let Some(bases) = class.child_by_field_name("superclasses") else {
            return found.bases;
        };
        let mut cursor = bases.walk();
        for base in bases.named_children(&mut cursor) {
            if !matches!(
                base.kind(),
                "keyword_argument" | "dictionary_splat" | "comment"
            ) {
                self.value(path, base, &mut found);
            }
        }
        found.bases
    }

    /// The classes an expression can be.
    fn value(&self, path: &'a str, node: Node<'a>, found: &mut Search<'a>) {
        let field = |field: &str| node.child_by_field_name(field);
        match node.kind() {
            "identifier" => self.name(path, self.files[path].node_text(&node), found),
            "subscript" => match field("value") {
                Some(value) => self.value(path, value, found),
                None => found.bases.open = true,
            },
            "attribute" => {
                let (Some(object), Some(name)) = (field("object"), field("attribute")) else {
                    found.bases.open = true;
                    return;
                };
                let name = self.files[path].node_text(&name);
                for place in self.places(path, object, name, found) {
                    self.member(&place, name, found);
                }
            }
            "none" => {}
            _ => found.bases.open = true,
        }
    }

    /// The modules `object` can be in `object.name`. For anything else that holds `name` the
    /// answer goes into `found`.
    fn places(
        &self,
        path: &'a str,
        object: Node<'a>,
        name: &'a str,
        found: &mut Search<'a>,
    ) -> Vec<Place> {
        let module = self.module(path);
        let field = |field: &str| object.child_by_field_name(field);
        let mut places = Vec::new();
        match (object.kind(), field("object"), field("attribute")) {
            ("identifier", ..) => {
                let text = module.parsed.node_text(&object);
                let Some(bounds) = module.names.bound.get(text) else {
                    return vec![Place::imported(path, text)];
                };
                for bound in bounds {
                    match bound {
                        Bound::Module(module) => places.push(Place::imported(path, module)),
                        Bound::Member(from, name) => {
                            places.extend(self.inner(Place::imported(path, from), name, found));
                        }
                        // The names of a file are read whatever the scope.
                        Bound::Class if module.names.bound.contains_key(name) => {
                            self.name(path, name, found);
                        }
                        Bound::Class | Bound::Value(_) | Bound::Unknown => found.bases.open = true,
                    }
                }
            }
            ("attribute", Some(outer), Some(inner)) => {
                let inner = module.parsed.node_text(&inner);
                for place in self.places(path, outer, name, found) {
                    places.extend(self.inner(place, inner, found));
                }
            }
            _ => found.bases.open = true,
        }
        places
    }

    /// `name` of `outer` as a module. Where a module of the repository binds it to something else,
    /// that can hold any class.
    fn inner(&self, outer: Place, name: &str, found: &mut Search<'a>) -> Option<Place> {
        let inner = outer.inner(name);
        let binds = |path: &'a str| {
            let names = self.module(path).names;
            names.bound.contains_key(name) || !names.stars.is_empty()
        };
        if self.files_of(&inner).is_empty() && self.files_of(&outer).into_iter().any(binds) {
            found.bases.open = true;
            return None;
        }
        Some(inner)
    }

    fn files_of(&self, place: &Place) -> Vec<&'a str> {
        let stem = place.path.rsplit('/').next().unwrap_or_default();
        let files = self.modules.get(stem).into_iter().flatten().copied();
        files
            .filter(|path| {
                let before = module_path(path).strip_suffix(place.path.as_str());
                before.is_some_and(|before| {
                    before.is_empty() || !place.whole && before.ends_with('/')
                })
            })
            .collect()
    }

    fn name(&self, path: &'a str, name: &'a str, found: &mut Search<'a>) {
        if let Some(pending) = found.seen.get(&(path, name)) {
            // A module that imports the name from a namesake of its own leads back here.
            if *pending {
                found.bases.named.insert(name);
            }
            return;
        }
        found.seen.insert((path, name), true);
        let module = self.module(path);
        for bound in module.names.bound.get(name).into_iter().flatten() {
            match bound {
                Bound::Class => {
                    found.bases.known.insert((path, name));
                }
                Bound::Module(_) => {
                    found.bases.named.insert(name);
                }
                Bound::Member(from, name) => {
                    self.member(&Place::imported(path, from), name, found);
                }
                Bound::Value(value) => self.value(path, *value, found),
                Bound::Unknown => found.bases.open = true,
            }
        }
        if !module.names.bound.contains_key(name) {
            // A builtin, or behind `import *`.
            found.bases.named.insert(name);
            for from in &module.names.stars {
                let from = Place::imported(path, from);
                let files = self.files_of(&from);
                found.bases.open |= files.is_empty() && from.whole;
                for path in files {
                    self.name(path, name, found);
                }
            }
        }
        found.seen.insert((path, name), false);
    }

    /// `name` of a module: what the files of that module bind it to, else the name.
    fn member(&self, from: &Place, name: &'a str, found: &mut Search<'a>) {
        let files = self.files_of(from);
        found.bases.open |= files.is_empty() && from.whole;
        if files.is_empty() {
            found.bases.named.insert(name);
        }
        for path in files {
            let names = self.module(path).names;
            let unread = names.computed || from.whole && names.stars.is_empty();
            found.bases.open |= unread && !names.bound.contains_key(name);
            self.name(path, name, found);
        }
    }

    fn module(&self, path: &'a str) -> Module<'a> {
        let parsed = &self.files[path];
        let mut names = self.names.borrow_mut();
        let names = names
            .entry(path)
            .or_insert_with(|| Rc::new(names_of(parsed)));
        Module {
            parsed,
            names: names.clone(),
        }
    }
}

/// The last name of each base in the class header: `Base`, `m.Base`, `Base[T]`.
fn base_names<'a>(parsed: &'a ParsedFile, class: Node<'a>) -> Vec<&'a str> {
    let Some(bases) = class.child_by_field_name("superclasses") else {
        return Vec::new();
    };
    let mut cursor = bases.walk();
    let names = bases.named_children(&mut cursor).filter_map(|mut base| {
        if base.kind() == "subscript" {
            base = base.child_by_field_name("value")?;
        }
        match base.kind() {
            "identifier" => Some(parsed.node_text(&base)),
            "attribute" => Some(parsed.node_text(&base.child_by_field_name("attribute")?)),
            _ => None,
        }
    });
    names.collect()
}

/// `pkg/mod.py` as `pkg/mod`, `pkg/__init__.py` as `pkg`.
fn module_path(path: &str) -> &str {
    let path = path.rsplit_once('.').map_or(path, |(path, _)| path);
    match path {
        "__init__" => "",
        _ => path.strip_suffix("/__init__").unwrap_or(path),
    }
}

/// Every statement below `node`, blocks and definitions included.
fn statements<'a>(node: Node<'a>, visit: &mut impl FnMut(Node<'a>)) {
    visit(node);
    let mut cursor = node.walk();
    for child in node.named_children(&mut cursor) {
        let kind = child.kind();
        if ["_statement", "_clause", "_definition"]
            .iter()
            .any(|end| kind.ends_with(end))
            || kind == "block"
        {
            statements(child, visit);
        }
    }
}

fn names_of(parsed: &ParsedFile) -> Names<'_> {
    let mut names = Names::default();
    statements(parsed.tree.root_node(), &mut |node| {
        let field = |field: &str| node.child_by_field_name(field);
        let mut bind = |name: &Node<'_>, bound| {
            let name = parsed.node_text(name);
            names.bound.entry(name).or_default().push(bound);
        };
        let mut cursor = node.walk();
        match node.kind() {
            "class_definition" => {
                if let Some(name) = field("name") {
                    bind(&name, Bound::Class);
                }
            }
            "import_statement" | "import_from_statement" => {
                let from = field("module_name").map(|module| parsed.node_text(&module));
                let star = node.named_children(&mut cursor);
                if star
                    .last()
                    .is_some_and(|last| last.kind() == "wildcard_import")
                {
                    names.stars.extend(from);
                    return;
                }
                for import in node.children_by_field_name("name", &mut cursor) {
                    let alias = import.child_by_field_name("alias");
                    let name = import.child_by_field_name("name").unwrap_or(import);
                    // `import p.a` binds `p`.
                    let name = match (from, alias) {
                        (None, None) => name.named_child(0).unwrap_or(name),
                        _ => name,
                    };
                    let text = parsed.node_text(&name);
                    let bound = from.map_or(Bound::Module(text), |from| Bound::Member(from, text));
                    bind(&alias.unwrap_or(name), bound);
                }
            }
            "function_definition" => {
                let name = field("name").map(|name| parsed.node_text(&name));
                let around = node.parent().map(|parent| parent.kind());
                names.computed |= name == Some("__getattr__") && around == Some("module");
                for (_, start, end) in parsed.function_parameter_occurrences(&node) {
                    if let Some(name) = parsed.source.get(start..end) {
                        names.bound.entry(name).or_default().push(Bound::Unknown);
                    }
                }
            }
            "for_statement" => {
                if let Some(target) = field("left").filter(|left| left.kind() == "identifier") {
                    bind(&target, Bound::Unknown);
                }
            }
            "expression_statement" => {
                let mut assignment = node.named_child(0);
                let mut targets = Vec::new();
                while let Some(next) = assignment.filter(|node| node.kind() == "assignment") {
                    targets.extend(next.child_by_field_name("left"));
                    assignment = next.child_by_field_name("right");
                }
                let Some(value) = assignment else {
                    return;
                };
                for target in targets {
                    match target.kind() {
                        "identifier" => bind(&target, Bound::Value(value)),
                        "pattern_list" | "tuple_pattern" => {
                            let mut cursor = target.walk();
                            let inner = target.named_children(&mut cursor);
                            for name in inner.filter(|name| name.kind() == "identifier") {
                                bind(&name, Bound::Unknown);
                            }
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    });
    names
}
