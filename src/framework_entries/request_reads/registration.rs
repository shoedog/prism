//! Certified registrations of the handler-parameter rule (lane 6 port, S1b; Refs #845): the
//! pilot script's `_hp_registrations` and `_hp_route` in GATE mode, with prism's receiver proof in
//! place of the script's own (`_hp_receiver`'s binding proof is not ported).
//!
//! A registration is certified when the handler file has a census, `fastapi` is absent from the
//! repository by the inventory's certificate, and the site is a `get`/`post`/`put`/`delete`/
//! `patch`/`api_route`/`websocket` decorator or an `add_api_route` statement on a bare name that
//! prism's listing proves to be a router allocated in the same file under that name, with no
//! positional or unpacked constructor argument, a string `prefix=` (if any) that is a template
//! not ending in `/`, bindable registration arguments, a literal method list (if any) and a path
//! whose string value, after the prefix, parses as a template. The definition is a module-level
//! `def` with no type parameters, no member write of its name and no decorator that mutates its
//! argument; its signature has the installable shape. A decorator stack is closed bottom-up and
//! stops at the first site that is not certified; an `add_api_route` names, by its only binding
//! before the call, a definition whose whole stack is certified. Parameter decisions are not made
//! here (S2 onward). Every certified registration is kept, admitted or not, so a consumer selects
//! the earliest site first and admits it second.
use super::inventory::{Inventory, ModuleLookup};
use super::module::{member_path, positional_arguments, ModuleCensus, StatementKind};
use super::rows::PythonLines;
use super::syntax::{children, dotted, field, identifier, is_store, preorder, ungroup};
use super::template::{methods_ok, py_string, template};
use crate::ast::ParsedFile;
use crate::framework_entries::routes::{
    CallbackStatus, Framework, Reason, Receiver, Route, RouteTable, RouterId, Site, SiteRulings,
};
use std::collections::{BTreeMap, BTreeSet};
use tree_sitter::Node;

/// One certified registration of a module-level handler.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Registration {
    pub file: String,
    /// The decorator statement or the install call, as the listing spans it.
    pub site: (usize, usize),
    /// The script's site position: the decorator's `@`, or the install call (1-based line, UTF-8
    /// byte column).
    pub line: usize,
    pub column: usize,
    pub method: String,
    pub websocket: bool,
    pub receiver: String,
    /// The constructor call of the receiver's allocation.
    pub allocation_byte: usize,
    pub prefix: String,
    /// Capture names and converters in template order.
    pub captures: Vec<(String, String)>,
    /// One literal path token under a literal prefix.
    pub exact: bool,
    pub callback: Handler,
    /// Rank among the handler's registrations by script site position.
    pub order: usize,
    pub admission: Admission,
    /// The native per-site option ruling of the site, which does not veto admission (controller
    /// ruling R1): a consumer reads `admission`, and a flagged admitted row is counted by keyword.
    pub option_ruling: OptionRuling,
    /// The listing row's `candidate`, which does not veto admission.
    pub candidate: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Handler {
    pub name: String,
    /// First decorator (else the `def`) through the end of the body, as the listing spans it.
    pub start_byte: usize,
    pub end_byte: usize,
}

/// Whether the native listing admits a certified registration, and if not, the first reason.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Admission {
    Admitted,
    /// No resolved callback of the listing row spans the certified handler.
    CallbackUnresolved,
    /// The listing reports `unsupported_registration` at the site.
    UnsupportedRegistration,
}

/// The native per-site option ruling of a registration's site (`site_ruling.rs`): a flag beside
/// the admission, never a veto.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OptionRuling {
    /// The native rule admits the site's options.
    Ok,
    /// The native rule refuses the site's options; `keyword` is the (NFKC-normalized) keyword that
    /// refuses them, or a parenthesized cause that is no keyword (`(unpacked)`, `(arguments)`, ..;
    /// `(unruled)` when the ruling has no verdict for the site).
    Refused { keyword: String },
}

impl OptionRuling {
    /// The refusing keyword, `None` when the ruling admits the site.
    pub fn keyword(&self) -> Option<&str> {
        match self {
            Self::Ok => None,
            Self::Refused { keyword } => Some(keyword),
        }
    }
}

const VERBS: &[&str] = &["get", "post", "put", "delete", "patch"];
const SETATTR: &[&str] = &["setattr", "delattr", "builtins.setattr", "builtins.delattr"];

/// The certified registrations of every loaded file, against the listing `table` computed over
/// the inventory's Python files and the per-site option `rulings` of the same index.
pub(crate) fn certify(
    inventory: &Inventory,
    table: &RouteTable,
    rulings: &SiteRulings,
) -> Vec<Registration> {
    let mut listed: BTreeMap<&str, Vec<&Route>> = BTreeMap::new();
    for route in table.routes() {
        if route.framework == Framework::FastApi {
            listed
                .entry(route.site.file.as_str())
                .or_default()
                .push(route);
        }
    }
    let unsupported: BTreeSet<_> = (table.summary().diagnostics.iter())
        .filter(|diagnostic| diagnostic.reason == Reason::UnsupportedRegistration)
        .map(|diagnostic| span_key(&diagnostic.site))
        .collect();
    let mut out = Vec::new();
    for (path, routes) in listed {
        let Some(file) = inventory.files().get(path) else {
            continue;
        };
        let native = inventory.resolve("fastapi", 0, path) == ModuleLookup::Absent
            && path != "fastapi.py"
            && !path.starts_with("fastapi/");
        let Some(census) = ModuleCensus::build(file).filter(|_| native) else {
            continue;
        };
        let module = Module {
            path,
            file,
            census,
            routes,
            lines: PythonLines::new(&file.source),
        };
        for (site, handler) in module.registrations() {
            out.push(admit(&file.source, site, handler, &unsupported, rulings));
        }
    }
    out
}

/// A span end as the listing's convention states it (spans5): a trailing comment on the last
/// line is inside the span and the line break is not. tree-sitter's comment token takes the `\r`
/// of a CRLF break, so an end after it moves back over it.
fn line_end(source: &str, end: usize) -> usize {
    match source.as_bytes().get(..end) {
        Some([.., b'\r']) => end - 1,
        _ => end,
    }
}

pub(super) fn span_key(site: &Site) -> (&str, usize, usize) {
    (&site.file, site.start_byte, site.end_byte)
}

fn admit<'t>(
    source: &str,
    site: Certified<'t, '_>,
    handler: Handler,
    unsupported: &BTreeSet<(&str, usize, usize)>,
    rulings: &SiteRulings,
) -> Registration {
    let route = site.route;
    Registration {
        file: route.site.file.clone(),
        site: (route.site.start_byte, line_end(source, route.site.end_byte)),
        line: site.line,
        column: site.column,
        method: site.method,
        websocket: site.websocket,
        receiver: site.receiver,
        allocation_byte: site.allocation_byte,
        prefix: site.prefix,
        captures: site.captures,
        exact: site.exact,
        admission: admission(source, route, &handler, unsupported),
        option_ruling: option_ruling(route, rulings),
        callback: handler,
        order: site.order,
        candidate: route.candidate == Some(true),
    }
}

/// The study's listing predicate (a resolved callback spanning the certified handler, no
/// `unsupported_registration` at the site; the row is a FastAPI router row by construction and
/// neither `candidate` nor the option ruling vetoes).
pub(super) fn admission(
    source: &str,
    route: &Route,
    handler: &Handler,
    unsupported: &BTreeSet<(&str, usize, usize)>,
) -> Admission {
    let resolved = route.callbacks.iter().any(|callback| {
        matches!(&callback.status, CallbackStatus::Resolved { identity, .. }
            if identity.file == route.site.file
                && identity.start_byte == handler.start_byte
                && line_end(source, identity.end_byte) == handler.end_byte)
    });
    if !resolved {
        Admission::CallbackUnresolved
    } else if unsupported.contains(&span_key(&route.site)) {
        Admission::UnsupportedRegistration
    } else {
        Admission::Admitted
    }
}

/// The option ruling of the listing row's site; a site the ruling has no verdict for (no
/// registration call by the ruling's reading) is refused as `(unruled)`, failing closed.
pub(super) fn option_ruling(route: &Route, rulings: &SiteRulings) -> OptionRuling {
    match rulings.get(&route.site) {
        Some(None) => OptionRuling::Ok,
        Some(Some(keyword)) => OptionRuling::Refused {
            keyword: keyword.clone(),
        },
        None => OptionRuling::Refused {
            keyword: "(unruled)".to_owned(),
        },
    }
}

struct Module<'t, 'r> {
    path: &'r str,
    file: &'t ParsedFile,
    census: ModuleCensus,
    routes: Vec<&'r Route>,
    lines: PythonLines,
}

/// One site that `_hp_route` certifies, before admission.
struct Certified<'t, 'r> {
    route: &'r Route,
    origin: Node<'t>,
    line: usize,
    column: usize,
    method: String,
    websocket: bool,
    receiver: String,
    allocation_byte: usize,
    prefix: String,
    captures: Vec<(String, String)>,
    exact: bool,
    order: usize,
}

/// A module-level definition: the statement (the `decorated_definition` when decorated) and the
/// `function_definition`.
#[derive(Clone, Copy)]
struct Definition<'t> {
    statement: Node<'t>,
    def: Node<'t>,
}

impl<'t> Definition<'t> {
    fn decorators(self) -> Vec<Node<'t>> {
        children(self.statement)
            .into_iter()
            .filter(|node| node.kind() == "decorator")
            .collect()
    }
}

impl<'t, 'r> Module<'t, 'r> {
    /// `_hp_registrations` for FastAPI, with each handler's sites in script order.
    fn registrations(&self) -> Vec<(Certified<'t, 'r>, Handler)> {
        let root = self.file.tree.root_node();
        let definitions: BTreeMap<usize, Definition<'t>> = children(root)
            .into_iter()
            .filter_map(definition)
            .map(|definition| (definition.def.start_byte(), definition))
            .collect();
        let mut registered: BTreeMap<usize, Vec<Certified<'t, 'r>>> = BTreeMap::new();
        let mut transparent = BTreeSet::new();
        for (&start, &definition) in &definitions {
            if !self.eligible(definition, &definitions) {
                continue;
            }
            let installable = installable(definition.def);
            let mut complete = true;
            for decorator in definition.decorators().into_iter().rev() {
                match self.route(decorator, true).filter(|_| installable) {
                    Some((site, _)) => registered.entry(start).or_default().push(site),
                    None => {
                        complete = false;
                        break;
                    }
                }
            }
            if complete {
                transparent.insert(start);
            }
        }
        for statement in children(root) {
            let [expression] = children(statement)[..] else {
                continue;
            };
            if statement.kind() != "expression_statement" {
                continue;
            }
            let Some((site, Some(endpoint))) = self.route(ungroup(expression), false) else {
                continue;
            };
            let endpoint = ungroup(endpoint);
            if endpoint.kind() != "identifier" {
                continue;
            }
            let name = identifier(self.file, endpoint);
            let binding = self.census.binding(&name, Some(site.origin.start_byte()));
            let Some(binding) = binding.filter(|b| b.statement == StatementKind::Def) else {
                continue;
            };
            let target = definitions.get(&binding.start_byte);
            if transparent.contains(&binding.start_byte)
                && target.is_some_and(|d| installable(d.def))
            {
                registered.entry(binding.start_byte).or_default().push(site);
            }
        }
        let mut out = Vec::new();
        for (start, mut sites) in registered {
            let handler = self.handler(definitions[&start]);
            sites.sort_by_key(|site| (site.line, site.column));
            for (order, mut site) in sites.into_iter().enumerate() {
                site.order = order;
                out.push((site, handler.clone()));
            }
        }
        out.sort_by_key(|(site, handler)| (handler.start_byte, site.order));
        out
    }

    /// No type parameters, no member write of the name, no decorator that mutates its argument.
    fn eligible(
        &self,
        definition: Definition<'t>,
        definitions: &BTreeMap<usize, Definition<'t>>,
    ) -> bool {
        let def = definition.def;
        let Some(name) = field(def, "name") else {
            return false;
        };
        field(def, "type_parameters").is_none()
            && !self
                .census
                .changed(&identifier(self.file, name), None, true)
            && !(definition.decorators().into_iter()).any(|d| self.mutates(d, definitions))
    }

    fn handler(&self, definition: Definition<'t>) -> Handler {
        let name =
            field(definition.def, "name").map_or_else(String::new, |n| identifier(self.file, n));
        Handler {
            name,
            start_byte: definition.statement.start_byte(),
            end_byte: line_end(&self.file.source, definition.def.end_byte()),
        }
    }

    /// `_hp_route` for FastAPI in GATE mode: the certified site and the endpoint argument.
    fn route(
        &self,
        origin: Node<'t>,
        decorated: bool,
    ) -> Option<(Certified<'t, 'r>, Option<Node<'t>>)> {
        let expression = match decorated {
            true => *children(origin).first()?,
            false => origin,
        };
        let call = ungroup(expression);
        let function = ungroup(field(call, "function").filter(|_| call.kind() == "call")?);
        let object = ungroup(field(function, "object").filter(|_| function.kind() == "attribute")?);
        let method = identifier(self.file, field(function, "attribute")?);
        let known = VERBS.contains(&method.as_str())
            || ["api_route", "websocket"].contains(&method.as_str());
        let install = method == "add_api_route";
        if object.kind() != "identifier" || decorated == install || !(known || install) {
            return None;
        }
        let receiver = identifier(self.file, object);
        let (route, identity) = self.listed(origin, &receiver)?;
        let (allocation_byte, prefix, prefix_literal) = self.receiver(identity)?;
        let places: &[&str] = match decorated {
            true => &["path"],
            false => &["path", "endpoint"],
        };
        let slots = bind(self.file, call, places)?;
        if !methods_ok(self.file, slots.get("methods").copied()) {
            return None;
        }
        let (path, path_literal) = py_string(self.file, *slots.get("path")?)?;
        if !path.is_empty() && !path.starts_with('/') {
            return None;
        }
        let captures = template(&format!("{prefix}{path}"))?;
        let (line, column) = self.lines.position(origin.start_byte());
        let site = Certified {
            route,
            origin,
            line,
            column,
            websocket: method == "websocket",
            method,
            receiver,
            allocation_byte,
            prefix,
            captures,
            exact: path_literal && prefix_literal,
            order: 0,
        };
        Some((site, slots.get("endpoint").copied()))
    }

    /// The one FastAPI listing row at `origin` whose receiver is a router allocated in this file
    /// at module level under the name the site spells.
    fn listed(&self, origin: Node<'t>, receiver: &str) -> Option<(&'r Route, &'r RouterId)> {
        let span = (origin.start_byte(), origin.end_byte());
        let rows: Vec<&Route> = (self.routes.iter().copied())
            .filter(|route| (route.site.start_byte, route.site.end_byte) == span)
            .collect();
        let [route] = rows[..] else {
            return None;
        };
        match &route.receiver {
            Receiver::Router { identity, .. }
                if identity.file == self.path
                    && identity.binding == receiver
                    && identity.invocations.is_empty() =>
            {
                Some((route, identity))
            }
            _ => None,
        }
    }

    /// The allocation's constructor call, the value of a module-level `name = ..` (or
    /// `name: T = ..`) statement binding the receiver's name: no positional or unpacked argument,
    /// and a `prefix=` string (absent: empty and literal) that is empty or a template not ending
    /// in `/`.
    fn receiver(&self, identity: &RouterId) -> Option<(usize, String, bool)> {
        let byte = identity.construction_byte;
        let root = self.file.tree.root_node();
        let mut node = root.descendant_for_byte_range(byte, byte)?;
        while node.kind() != "call" || node.start_byte() != byte {
            node = node.parent().filter(|parent| parent.start_byte() == byte)?;
        }
        let mut value = node;
        while let Some(group) = value
            .parent()
            .filter(|p| p.kind() == "parenthesized_expression")
        {
            value = group;
        }
        let assignment = value.parent().filter(|p| p.kind() == "assignment")?;
        let statement = assignment
            .parent()
            .filter(|p| p.kind() == "expression_statement")?;
        let target = ungroup(field(assignment, "left")?);
        let allocated = field(assignment, "right") == Some(value)
            && statement
                .parent()
                .is_some_and(|module| module.kind() == "module")
            && target.kind() == "identifier"
            && identifier(self.file, target) == identity.binding;
        if !allocated {
            return None;
        }
        let slots = bind(self.file, node, &[])?;
        let (prefix, literal) = match slots.get("prefix") {
            None => (String::new(), true),
            Some(&value) => py_string(self.file, value)?,
        };
        if !prefix.is_empty() && (prefix.ends_with('/') || template(&prefix).is_none()) {
            return None;
        }
        Some((byte, prefix, literal))
    }

    /// `_hp_decorator_mutates`: a decorator naming a module-level function (its only binding
    /// before the decorator) that writes a member of its first positional parameter or of an
    /// alias of it, or passes either to `setattr`/`delattr`. Aliases are closed under every
    /// one-name assignment of a name in the set, in any order (the script takes them in `ast.walk`
    /// order, so this finds as many or more: stricter).
    fn mutates(&self, decorator: Node<'t>, definitions: &BTreeMap<usize, Definition<'t>>) -> bool {
        let Some(expression) = children(decorator).first().map(|&e| ungroup(e)) else {
            return false;
        };
        if expression.kind() != "identifier" {
            return false;
        }
        let name = identifier(self.file, expression);
        let binding = self.census.binding(&name, Some(expression.start_byte()));
        let Some(target) = binding
            .filter(|binding| binding.statement == StatementKind::Def)
            .and_then(|binding| definitions.get(&binding.start_byte))
        else {
            return false;
        };
        let Some(first) = first_positional(self.file, target.def) else {
            return false;
        };
        let mut aliases = BTreeSet::from([first]);
        let mut pairs = Vec::new();
        preorder(target.statement, |node| {
            pairs.extend(alias_pair(self.file, node));
            true
        });
        while let Some((alias, _)) = pairs
            .iter()
            .find(|(alias, source)| aliases.contains(source) && !aliases.contains(alias))
        {
            aliases.insert(alias.clone());
        }
        let mut found = false;
        preorder(target.statement, |node| {
            found |= self.mutation(node, &aliases);
            !found
        });
        found
    }

    fn mutation(&self, node: Node<'t>, aliases: &BTreeSet<String>) -> bool {
        match node.kind() {
            "attribute" | "subscript" if is_store(node) => member_path(self.file, node)
                .is_some_and(|path| aliases.contains(path.split('.').next().unwrap_or(&path))),
            "call" => {
                let callee = field(node, "function").and_then(|f| dotted(self.file, f));
                let first = positional_arguments(node).first().map(|&a| ungroup(a));
                callee.is_some_and(|callee| SETATTR.contains(&callee.as_str()))
                    && first.is_some_and(|first| {
                        first.kind() == "identifier"
                            && aliases.contains(&identifier(self.file, first))
                    })
            }
            _ => false,
        }
    }
}

/// A module-level `def` (decorated or not).
fn definition(statement: Node<'_>) -> Option<Definition<'_>> {
    let def = match statement.kind() {
        "function_definition" => statement,
        "decorated_definition" => field(statement, "definition")?,
        _ => return None,
    };
    (def.kind() == "function_definition").then_some(Definition { statement, def })
}

/// `_hp_bind_call(call, positional, keywords, lenient=True)`: positional arguments bound to the
/// leading names, keywords by name; `None` for too many positionals, any `*` or `**` argument,
/// or a name bound twice.
fn bind<'t>(
    file: &ParsedFile,
    call: Node<'t>,
    positional: &[&str],
) -> Option<BTreeMap<String, Node<'t>>> {
    let arguments = field(call, "arguments")?;
    let items = match arguments.kind() {
        "argument_list" => children(arguments),
        _ => vec![arguments],
    };
    let mut slots = BTreeMap::new();
    let mut index = 0;
    for item in items {
        let (name, value) = match item.kind() {
            "keyword_argument" => (
                identifier(file, field(item, "name")?),
                field(item, "value")?,
            ),
            "list_splat" | "dictionary_splat" => return None,
            _ => {
                let name = positional.get(index)?;
                index += 1;
                ((*name).to_owned(), item)
            }
        };
        if slots.insert(name, value).is_some() {
            return None;
        }
    }
    Some(slots)
}

/// The installable signature shape of `_hp_installable`: positional-only parameters need `**`
/// and a default for every positional parameter, and `*args` needs `**`.
fn installable(def: Node<'_>) -> bool {
    let Some(parameters) = field(def, "parameters") else {
        return false;
    };
    let (mut positional, mut only, mut defaults) = (0, 0, 0);
    let (mut star, mut varargs, mut kwargs) = (false, false, false);
    for parameter in children(parameters) {
        let splat = match parameter.kind() {
            "typed_parameter" => children(parameter).first().map(|first| first.kind()),
            kind => Some(kind),
        };
        match splat {
            Some("positional_separator") => only = positional,
            Some("keyword_separator") => star = true,
            Some("list_splat_pattern") => (star, varargs) = (true, true),
            Some("dictionary_splat_pattern") => kwargs = true,
            _ if star => {}
            _ => {
                positional += 1;
                let default = matches!(
                    parameter.kind(),
                    "default_parameter" | "typed_default_parameter"
                );
                defaults += usize::from(default);
            }
        }
    }
    !(only > 0 && (!kwargs || defaults != positional)) && (!varargs || kwargs)
}

/// The name of the first positional parameter of `def`.
fn first_positional(file: &ParsedFile, def: Node<'_>) -> Option<String> {
    let parameter = *children(field(def, "parameters")?).first()?;
    let name = match parameter.kind() {
        "identifier" => parameter,
        "default_parameter" | "typed_default_parameter" => field(parameter, "name")?,
        "typed_parameter" => *children(parameter).first()?,
        _ => return None,
    };
    (name.kind() == "identifier").then(|| identifier(file, name))
}

/// `(target, source)` of a statement `target = source` / `target: T = source` with one name on
/// each side (`_hp_assignment` with a `Name` value).
fn alias_pair(file: &ParsedFile, node: Node<'_>) -> Option<(String, String)> {
    let statement = node
        .parent()
        .filter(|p| p.kind() == "expression_statement")?;
    if node.kind() != "assignment" || children(statement).len() != 1 {
        return None;
    }
    let target = ungroup(field(node, "left")?);
    let source = ungroup(field(node, "right")?);
    (target.kind() == "identifier" && source.kind() == "identifier")
        .then(|| (identifier(file, target), identifier(file, source)))
}
