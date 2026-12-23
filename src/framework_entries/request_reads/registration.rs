//! Certified registrations of the handler-parameter rule (lane 6 port, S1b; Refs #845): the
//! pilot script's `_hp_registrations` and `_hp_route` in GATE mode, with its receiver check
//! (`receiver.rs`) and, joined on top, prism's listing proof of the same receiver.
//!
//! A site is a script site when the handler file has a census, `fastapi` is absent from the
//! repository by the inventory's certificate and is shadowed under no K1 marked root, and the
//! site is a `get`/`post`/`put`/`delete`/`patch`/`api_route`/`websocket` decorator or an
//! `add_api_route` statement on a bare name whose receiver the frozen check certifies, with
//! bindable registration arguments, a literal method list (if any) and a path whose string value,
//! after the prefix, parses as a template. The definition is a module-level `def` with no type
//! parameters, no member write of its name and no decorator that mutates its argument; its
//! signature has the installable shape. A decorator stack is closed bottom-up and stops at the
//! first site that is not a script site; an `add_api_route` names, by its only binding before the
//! call, a definition whose whole stack is closed. A site where a formal is `_HP_INVALID` by the
//! one branch S2 decides (a captured bare `dict`/`list`, `formal.rs::uninstallable`) is refused;
//! other parameter decisions are not made here.
//!
//! The script ranks a handler's sites by position; the reader does not rank (S2 design K,
//! `sites.rs`): a handler has rows only when the widest syntactic reading of its sites holds
//! exactly one site and every decorator `@` is at column 0, so every row has `order` 0. Where the
//! reader cannot carry the script's verdict on that site (a literal it does not decode), or the
//! listing does not prove it, there is no row. Every row is kept, admitted or not, so a consumer
//! selects it first and admits it second.
use super::formal::{classify, formals, uninstallable, Class};
use super::inventory::{Inventory, ModuleLookup};
use super::module::{member_path, positional_arguments, ModuleCensus, StatementKind};
use super::receiver::{bind, k1_shadowed, receiver, Allocation};
use super::rows::PythonLines;
use super::sites::{column_zero, install_statement, widest, Installs, Site as Widest};
use super::syntax::{children, dotted, field, identifier, is_store, preorder, ungroup};
use super::template::{methods_ok, py_string, template, Verdict};
use crate::ast::ParsedFile;
use crate::framework_entries::routes::{
    CallbackStatus, Framework, Reason, Receiver, Route, RouteTable, Site, SiteRulings,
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
    /// Whether every formal of the handler (`self` and `cls` included) is classified `Scalar` or
    /// `Inert` against this site's captures (`formal.rs::classify`; S2 fold 1, E5). A flag, not a
    /// veto: where it is false a formal may be one the full script refuses the site for (an open
    /// K4 branch), so a consumer reads only rows where it is true.
    pub formals_classified: bool,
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
    certify_files(inventory, table, rulings, None)
}

/// `certify` restricted to the files of `only` (all of them for `None`): a file's rows depend
/// only on the inventory, the table and that file, so the result equals the full one filtered to
/// those files (S3, a review that holds a candidate in a few files).
pub(crate) fn certify_files(
    inventory: &Inventory,
    table: &RouteTable,
    rulings: &SiteRulings,
    only: Option<&BTreeSet<String>>,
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
        if only.is_some_and(|only| !only.contains(path)) {
            continue;
        }
        let Some(file) = inventory.files().get(path) else {
            continue;
        };
        let native = inventory.resolve("fastapi", 0, path) == ModuleLookup::Absent
            && path != "fastapi.py"
            && !path.starts_with("fastapi/")
            && !k1_shadowed(inventory, path, "fastapi");
        let Some(census) = ModuleCensus::build(file).filter(|_| native) else {
            continue;
        };
        let module = Module {
            path,
            file,
            census,
            routes,
            lines: PythonLines::new(&file.source),
            join: Join::Listed,
        };
        for (site, route, handler) in module.registrations() {
            let Some(route) = route else { continue };
            out.push(admit(
                &file.source,
                site,
                route,
                handler,
                &unsupported,
                rulings,
            ));
        }
    }
    out
}

/// Stage one of a review (S3): the rows of one file when the two answers that need the whole
/// repository are assumed to be yes (the framework resolves to the library, and the listing
/// admits the site), the file-local conditions of `registrations` being decided as they are in
/// the full load: the census, the widest reading, column 0, eligibility, the receiver, the
/// template and the installable shape. A row of the full load of the same bytes is one of these
/// rows with the same `callback`, `captures` and `exact`; a file named like the framework has
/// none.
pub(super) fn assumed(path: &str, file: &ParsedFile) -> Vec<Registration> {
    if path == "fastapi.py" || path.starts_with("fastapi/") {
        return Vec::new();
    }
    let Some(census) = ModuleCensus::build(file) else {
        return Vec::new();
    };
    let module = Module {
        path,
        file,
        census,
        routes: Vec::new(),
        lines: PythonLines::new(&file.source),
        join: Join::Assumed,
    };
    let rows = module.registrations();
    rows.into_iter()
        .map(|(site, _, callback)| {
            let certified = site.certified;
            Registration {
                file: path.to_owned(),
                site: site.origin,
                line: site.line,
                column: site.column,
                method: certified.method,
                websocket: certified.websocket,
                receiver: certified.receiver,
                allocation_byte: certified.allocation.byte,
                prefix: certified.allocation.prefix,
                captures: certified.captures,
                exact: certified.exact,
                callback,
                order: site.order,
                formals_classified: site.classified,
                admission: Admission::Admitted,
                option_ruling: OptionRuling::Ok,
                candidate: false,
            }
        })
        .collect()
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

fn admit(
    source: &str,
    site: Ranked<'_>,
    route: &Route,
    handler: Handler,
    unsupported: &BTreeSet<(&str, usize, usize)>,
    rulings: &SiteRulings,
) -> Registration {
    let certified = site.certified;
    Registration {
        file: route.site.file.clone(),
        site: (route.site.start_byte, line_end(source, route.site.end_byte)),
        line: site.line,
        column: site.column,
        method: certified.method,
        websocket: certified.websocket,
        receiver: certified.receiver,
        allocation_byte: certified.allocation.byte,
        prefix: certified.allocation.prefix,
        captures: certified.captures,
        exact: certified.exact,
        admission: admission(source, route, &handler, unsupported),
        option_ruling: option_ruling(route, rulings),
        callback: handler,
        order: site.order,
        formals_classified: site.classified,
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

/// How a certified site meets the native listing: through its row (`Listed`), or assumed to
/// have one, admitted (`Assumed`: stage one of a review, which decides every file-local condition
/// of a site before the repository is loaded; its rows are a superset of the listed ones).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Join {
    Listed,
    Assumed,
}

struct Module<'t, 'r> {
    path: &'r str,
    file: &'t ParsedFile,
    census: ModuleCensus,
    routes: Vec<&'r Route>,
    lines: PythonLines,
    join: Join,
}

/// One site that `_hp_route` may certify: `certified` is `None` where the reader cannot carry the
/// script's verdict (`Verdict::Unknown`).
struct ScriptSite<'t, 'r> {
    origin: Node<'t>,
    line: usize,
    column: usize,
    certified: Option<Certified<'r>>,
}

/// What `_hp_route` certifies, with the listing row that proves the same receiver (`None`: the
/// listing does not join, so the site keeps its rank and has no row).
struct Certified<'r> {
    route: Option<&'r Route>,
    method: String,
    websocket: bool,
    receiver: String,
    allocation: Allocation,
    captures: Vec<(String, String)>,
    exact: bool,
}

/// A script site with its rank among the handler's script sites.
struct Ranked<'r> {
    /// The decorator or the install call, as bytes.
    origin: (usize, usize),
    line: usize,
    column: usize,
    order: usize,
    classified: bool,
    certified: Certified<'r>,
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
    /// `_hp_registrations` for FastAPI under the single-site certificate (`sites.rs`): a handler
    /// whose widest reading holds exactly one site, every decorator `@` at column 0, has the row of
    /// that site when the script's closure reaches it and certifies it, rank 0.
    fn registrations(&self) -> Vec<(Ranked<'r>, Option<&'r Route>, Handler)> {
        let root = self.file.tree.root_node();
        let definitions: BTreeMap<usize, Definition<'t>> = children(root)
            .into_iter()
            .filter_map(definition)
            .map(|definition| (definition.def.start_byte(), definition))
            .collect();
        let installs = Installs::new(self.file, root);
        let mut out = Vec::new();
        for (&start, &definition) in &definitions {
            let Some(name) = field(definition.def, "name").map(|n| identifier(self.file, n)) else {
                continue;
            };
            let decorators = definition.decorators();
            let [site] = widest(self.file, &decorators, &name, &installs)[..] else {
                continue;
            };
            let column_zero = decorators.iter().all(|&d| column_zero(&self.lines, d));
            if !column_zero
                || !self.eligible(definition, &definitions)
                || trailing_comment_lines(self.file, definition.def)
            {
                continue;
            }
            let script_site = match site {
                // The script closes the stack bottom-up and stops at the first decorator that is no
                // script site; every other decorator is no verb call, so the site must be the last.
                Widest::Decorator(decorator) if decorators.last() == Some(&decorator) => {
                    self.route(decorator, true).map(|(site, _)| site)
                }
                Widest::Decorator(_) => None,
                // An install names a definition whose whole stack closes: one with no decorator.
                Widest::Install(call) if decorators.is_empty() && install_statement(call) => {
                    self.install(call, &name, start)
                }
                Widest::Install(_) => None,
            };
            let Some(ScriptSite {
                origin,
                line,
                column,
                certified: Some(certified),
            }) = script_site
            else {
                continue;
            };
            let formals = formals(self.file, definition.def);
            let refused = (formals.iter())
                .any(|formal| uninstallable(self.file, &self.census, formal, &certified.captures));
            if !installable(definition.def) || refused {
                continue;
            }
            let captured: BTreeSet<String> = (certified.captures.iter())
                .map(|(name, _)| name.clone())
                .collect();
            let classified = (formals.iter()).all(|formal| {
                !matches!(
                    classify(self.file, &self.census, formal, &captured),
                    Class::Unknown
                )
            });
            let route = certified.route;
            if route.is_some() || self.join == Join::Assumed {
                let ranked = Ranked {
                    origin: (origin.start_byte(), origin.end_byte()),
                    line,
                    column,
                    order: 0,
                    classified,
                    certified,
                };
                out.push((ranked, route, self.handler(definition)));
            }
        }
        out
    }

    /// The install `call` as the script reads it: certified, its endpoint the identifier `name`
    /// whose only binding before the call is the definition at `start`.
    fn install(&self, call: Node<'t>, name: &str, start: usize) -> Option<ScriptSite<'t, 'r>> {
        let (site, endpoint) = self.route(call, false)?;
        let endpoint = ungroup(endpoint?);
        if endpoint.kind() != "identifier" || identifier(self.file, endpoint) != name {
            return None;
        }
        let binding = self.census.binding(name, Some(site.origin.start_byte()))?;
        (binding.statement == StatementKind::Def && binding.start_byte == start).then_some(site)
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

    /// `_hp_route` for FastAPI in GATE mode: the script site and the endpoint argument, `None`
    /// when the script refuses the site.
    fn route(
        &self,
        origin: Node<'t>,
        decorated: bool,
    ) -> Option<(ScriptSite<'t, 'r>, Option<Node<'t>>)> {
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
        let name = identifier(self.file, object);
        let allocation = receiver(self.file, &self.census, &name, call.start_byte());
        let places: &[&str] = match decorated {
            true => &["path"],
            false => &["path", "endpoint"],
        };
        let slots = bind(self.file, call, places)?;
        let methods = methods_ok(self.file, slots.get("methods").copied());
        let path = Verdict::from(slots.get("path").copied()).and_then(|p| py_string(self.file, p));
        let verdict = (allocation.both(methods).both(path)).and_then(
            |((allocation, ()), (path, literal))| {
                let absolute = path.is_empty() || path.starts_with('/');
                let captures = template(&format!("{}{path}", allocation.prefix));
                Verdict::from(captures.filter(|_| absolute))
                    .map(|captures| (allocation, captures, literal))
            },
        );
        let certified = match verdict {
            Verdict::Refused => return None,
            Verdict::Unknown => None,
            Verdict::Certified((allocation, captures, literal)) => Some(Certified {
                route: match self.join {
                    Join::Listed => self.listed(origin, &name, allocation.byte),
                    Join::Assumed => None,
                },
                websocket: method == "websocket",
                method,
                receiver: name,
                exact: literal && allocation.literal,
                allocation,
                captures,
            }),
        };
        let (line, column) = self.lines.position(origin.start_byte());
        let site = ScriptSite {
            origin,
            line,
            column,
            certified,
        };
        Some((site, slots.get("endpoint").copied()))
    }

    /// The one FastAPI listing row at `origin` whose receiver is a router of this file bound
    /// under the name the site spells and constructed by the certified allocation's call.
    fn listed(&self, origin: Node<'t>, receiver: &str, allocation: usize) -> Option<&'r Route> {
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
                    && identity.invocations.is_empty()
                    && identity.construction_byte == allocation =>
            {
                Some(route)
            }
            _ => None,
        }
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

/// Whether comment-only lines end the function node after its last token (S2 fold 1, E3): the
/// script's callback ends at the last token, tree-sitter's function node at the last comment it
/// holds. A comment on the last token's line is inside both, so only a line break between the
/// last token that is no comment or line continuation and the node's end (a CRLF break's `\r`
/// excluded, as `line_end` does) refuses the handler.
fn trailing_comment_lines(file: &ParsedFile, def: Node<'_>) -> bool {
    let mut last = def.start_byte();
    let mut cursor = def.walk();
    let mut stack = vec![def];
    while let Some(node) = stack.pop() {
        if node.child_count() == 0 {
            let token = !matches!(node.kind(), "comment" | "line_continuation");
            if token && node.end_byte() > node.start_byte() {
                last = last.max(node.end_byte());
            }
            continue;
        }
        stack.extend(node.children(&mut cursor));
    }
    let end = line_end(&file.source, def.end_byte());
    let tail = file.source.as_bytes().get(last..end);
    tail.is_some_and(|tail| tail.iter().any(|&b| b == b'\n' || b == b'\r'))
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
