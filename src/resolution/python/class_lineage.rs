//! The classes above a Python class, by name (#1133 step 2). A base is named by the class it is
//! imported or assigned from: `import Base as Core`, `Core = Base` and a module that hands `Base`
//! on under another name all give `Base`. A class of the same name elsewhere counts too, and a base
//! that is computed or bound by a formal can be any class: the answer is only used to keep a guess.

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

type Names<'a> = BTreeMap<&'a str, Vec<Bound<'a>>>;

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
    above: RefCell<BTreeMap<String, Rc<Above<'a>>>>,
}

/// The names of all classes above one.
#[derive(Default)]
pub(super) struct Above<'a> {
    names: BTreeSet<&'a str>,
    /// Some base is not known.
    open: bool,
}

/// The names found so far, and what has been looked up: file and name.
#[derive(Default)]
struct Search<'a> {
    above: Above<'a>,
    seen: BTreeSet<(&'a str, &'a str)>,
}

impl Above<'_> {
    pub(super) fn can_be(&self, class: &str) -> bool {
        self.open || self.names.contains(class)
    }

    pub(super) fn holds(&self, class: &str) -> bool {
        self.names.contains(class)
    }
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

    /// The classes above every class called `class`.
    pub(super) fn above(&self, class: &str) -> Rc<Above<'a>> {
        if let Some(above) = self.above.borrow().get(class) {
            return above.clone();
        }
        let mut above = Above::default();
        let mut pending = vec![class.to_string()];
        while let Some(name) = pending.pop() {
            for (path, node) in self.classes.get(name.as_str()).into_iter().flatten() {
                let mut bases = Search::default();
                self.bases(path, *node, &mut bases);
                above.open |= bases.above.open;
                let names = bases.above.names.into_iter();
                let new = names.filter(|name| above.names.insert(name));
                pending.extend(new.map(str::to_string));
            }
        }
        let above = Rc::new(above);
        self.above
            .borrow_mut()
            .insert(class.to_string(), above.clone());
        above
    }

    fn bases(&self, path: &'a str, class: Node<'a>, found: &mut Search<'a>) {
        let Some(bases) = class.child_by_field_name("superclasses") else {
            return;
        };
        let mut cursor = bases.walk();
        for base in bases.named_children(&mut cursor) {
            if !matches!(
                base.kind(),
                "keyword_argument" | "dictionary_splat" | "comment"
            ) {
                self.value(path, base, found);
            }
        }
    }

    /// The classes an expression can be.
    fn value(&self, path: &'a str, node: Node<'a>, found: &mut Search<'a>) {
        let module = self.module(path);
        let field = |field: &str| node.child_by_field_name(field);
        match node.kind() {
            "identifier" => self.name(path, module.parsed.node_text(&node), found),
            "subscript" => match field("value") {
                Some(value) => self.value(path, value, found),
                None => found.above.open = true,
            },
            "attribute" => {
                let (Some(object), Some(name)) = (field("object"), field("attribute")) else {
                    found.above.open = true;
                    return;
                };
                let object = module.parsed.node_text(&object);
                let name = module.parsed.node_text(&name);
                let mut imported = Vec::new();
                for bound in module.names.get(object).into_iter().flatten() {
                    match bound {
                        Bound::Module(module) => imported.push(module.to_string()),
                        Bound::Member(module, name) => imported.push(format!("{module}.{name}")),
                        _ => {}
                    }
                }
                if imported.is_empty() {
                    imported.push(object.to_string());
                }
                for from in imported {
                    self.member(&from, name, found);
                }
            }
            "none" => {}
            _ => found.above.open = true,
        }
    }

    fn name(&self, path: &'a str, name: &'a str, found: &mut Search<'a>) {
        if !found.seen.insert((path, name)) {
            return;
        }
        let module = self.module(path);
        let Some(bounds) = module.names.get(name) else {
            // A builtin, or behind `import *`.
            found.above.names.insert(name);
            return;
        };
        for bound in bounds {
            match bound {
                Bound::Class | Bound::Module(_) => {
                    found.above.names.insert(name);
                }
                Bound::Member(from, name) => self.member(from, name, found),
                Bound::Value(value) => self.value(path, *value, found),
                Bound::Unknown => found.above.open = true,
            }
        }
    }

    /// `name` of the module `from`: what the files of that module bind it to, else the name.
    fn member(&self, from: &str, name: &'a str, found: &mut Search<'a>) {
        let from = from.trim_start_matches('.').replace('.', "/");
        let stem = from.rsplit('/').next().unwrap_or_default();
        let mut known = false;
        for path in self.modules.get(stem).into_iter().flatten() {
            let before = module_path(path).strip_suffix(from.as_str());
            let is_module = before.is_some_and(|before| before.is_empty() || before.ends_with('/'));
            if is_module && self.module(path).names.contains_key(name) {
                known = true;
                self.name(path, name, found);
            }
        }
        if !known {
            found.above.names.insert(name);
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

/// `pkg/mod.py` as `pkg/mod`, `pkg/__init__.py` as `pkg`.
fn module_path(path: &str) -> &str {
    let path = path.rsplit_once('.').map_or(path, |(path, _)| path);
    path.strip_suffix("/__init__").unwrap_or(path)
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
    let mut names = Names::new();
    statements(parsed.tree.root_node(), &mut |node| {
        let field = |field: &str| node.child_by_field_name(field);
        let mut bind = |name: &Node<'_>, bound| {
            let name = parsed.node_text(name);
            names.entry(name).or_default().push(bound);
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
                for import in node.children_by_field_name("name", &mut cursor) {
                    let alias = import.child_by_field_name("alias");
                    let name = import.child_by_field_name("name").unwrap_or(import);
                    let text = parsed.node_text(&name);
                    let bound = from.map_or(Bound::Module(text), |from| Bound::Member(from, text));
                    bind(&alias.unwrap_or(name), bound);
                }
            }
            "function_definition" => {
                for (_, start, end) in parsed.function_parameter_occurrences(&node) {
                    if let Some(name) = parsed.source.get(start..end) {
                        names.entry(name).or_default().push(Bound::Unknown);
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
