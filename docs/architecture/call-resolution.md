# Call Resolution, Scope Graphs & Module Routes

> Subsystem specifications referenced from `AGENTS.md` (loaded on demand).

## S3 Call Resolution Ladder, Rust Scope Graph & Go Package Resolution

Navigation and CPG call resolution share one ordered ladder (S3),
`CallGraph::resolve_call_site` in `src/resolution.rs`, which returns each callee
with a `ResolutionConfidence` (`Exact` | `NameOnly`) and a `ResolutionKind`. The
rungs (R1–R7): qualified `T::m`/`mod::T::m` and `Self::`/`self.`/receiver-var
calls bind via a per-`(owner, name)` method index (Rust trait impls are dual-keyed
under the trait, demoted when >1 impl); authoritative Rust `Self::` calls reach
the dedicated Self allow-list. The caller must be a direct method of a module-level
impl, whose raw self type resolves to the selected in-repo type scope (never a
trait-only key for an alias or external self type), with no nested named item between the method and the call. Closures, async
blocks and inline const blocks retain Self. The singleton target must always be inherent, with an unambiguous syntax identity
checked before the same-impl shortcut. Otherwise it must have identical whitespace-normalized
self-type syntax (including generic arguments). If either impl has generic
parameters or a where clause, both generics and where clauses must also match
textually. Normalization compares syntax-token sequences, preserving token
boundaries and literal contents. Cross-impl generic/composite self types or
constrained headers additionally require the same lexical module (same file and
enclosing module nodes); plain nominal paths retain cross-file support. This is
a conservative restriction because equal argument/bound text can name different
types in different modules. All trait targets (including same-impl targets), local impls, missing syntax/owner evidence,
trait-default callers, any in-repo trait default with the callee name, and pools
with zero or multiple candidates drop as UnknownName; there is no NameOnly fan-out.
The target must be accessible: public methods pass, pub(crate) requires the same
crate root, and private or other restricted forms require the caller's module to
be the defining module or a descendant (including out-of-line modules). Other
pub(super)/pub(in ...) cases conservatively refuse. A same-named variant on any
in-repo enum with the self type's name vetoes the edge; variants on differently
named enums do not. Enum and variant names canonicalize raw identifier spelling.
Only new Self edges (main gives UnknownName) refuse when the caller's modeled
crate or a reachable in-repo dependency contains a non-ASCII Rust identifier token
(references and macro tokens count; literals/comments do not); unassigned files
count toward every possible crate. Main's outcomes and source-spelled FunctionIds
are preserved; main's identifier byte comparison belongs to #528.
Trait-impl callers may still call inherent targets.
Ambiguous impl metadata and macro-token calls without a parsed call expression
also refuse.
External, std, derive and macro-generated impls remain outside the existing owner
index model. Rust std/core/alloc paths, scope-selected imports/aliases and known external crate paths filter each owner/function candidate against declarations in that target's own crate using a graph-cached lookup that excludes generic barriers, only with complete scope facts and external-prefix proof; lexical in-repo roots and receiver annotations take precedence, surviving targets retain main's kind/confidence, and missing facts, poisoned roots, macro-hidden declarations, facade re-exports, chained imports and external globs keep main's behavior; the eight-corpus audit identifies no correct-edge losses among 88 Exact/204 total removals. Accepted cost: a crate that declares a type or trait with the std name loses correct edges to its own impls of or for the std item (for example `std::error::Error::source(e)` in a crate that declares `enum Error` and implements `std::error::Error` loses its correct NameOnly candidates; the `ExitCode` fixture is one instance). The filter also fails open, keeping wrong edges, when the `std` root lookup is Poisoned by an unexpanded glob or macro, or when the target file is attached to no crate because its `mod` is macro-hidden. Mixed-edition workspaces and `extern crate self` supply no external proof.
A Rust `pub(in path)` item is visible to call sites inside the named ancestor module: after population `rust_populator/restrict.rs` places the path (`crate`/`self`/`super` anchor, each segment naming the next module on the item's own module chain) and sets the binding's restrict; a path it cannot place (not anchored, not an ancestor, through a re-export, `pub(in ..) use`) stays unknown and refuses as before.
A Rust self import (`use p::{self}`, `use p::{self as m}`) binds the module in the type namespace only (Rust Reference, "self imports"), and `{self as m}` binds `m` to `p` (the trailing `self` marker is not a path segment; a leading `self::` anchor is kept). A `crate`/`self`/`super::super` prefix written before a macro-argument call (`assert!(super::super::f(x))`) is kept in `CallSite::path_anchor` and read only by the authoritative route (`resolution/rust/path_anchor.rs`); `callee_name`, the span and every other consumer see the chain from its first identifier as before. Qualified paths start at the enclosing module and do not see block-scope imports or modules (#768); the newly admitted forms refuse where that matters: a `{self as m}` path with a block-scope `m` between the site and its module.

A Rust `#[path = "x.rs"] mod m;` resolves relative to the DECLARING FILE'S directory, not its `<stem>/` directory (Rust Reference, "Modules", the `path` attribute; #765): `src/a.rs` mounts `src/x.rs`, `src/a/mod.rs` and a crate root mount beside themselves. Inside an inline `mod` block the path is relative to that module's directory (the file's directory for a mod-rs file, `<stem>/` for a non-mod-rs file, plus the inline names); an inline module's own `#[path = "p"]` is the directory its children live in, relative to the file's directory. A `#[path]`-loaded file is treated like a mod-rs file, so its children are its siblings. `.`/`..` segments are normalized, and an absolute or root-escaping path names no file; `#[cfg_attr(.., path = ..)]` is not read (the default `m.rs` location is used). A module declared inside a block (a fn body) drops the pending `<stem>/` of a non-mod-rs file: `fn f() { mod i { #[path = "x.rs"] mod m; } }` in `src/a/b.rs` is `src/a/i/x.rs`; an inline module whose own `#[path]` is absolute or climbs out of the repository leaves its children nothing to find. A file loaded by more than one `mod` item (a plain `mod b;` and `#[path = "b.rs"] mod b;`) is populated once per OCCURRENCE with its own parent and child directory (an active-file stack stops `#[path]` cycles); a site inside such a file (`ScopeGraph::multi_occurrence_files`) cannot be tied to one occurrence and keeps only an unqualified callee whose targets are in its own file (a `crate::`/`super::`/module path can mean a different item per occurrence). Crate roots by convention are the package-level `tests/*.rs`, `benches/*.rs`, `examples/*.rs` (never below a `src/` segment, which holds modules) plus `src/lib.rs`, `src/main.rs`, `src/bin/*`; a real `tests/probe.rs` that is also `#[path]`-mounted is two occurrences. Because the placement is rustc's, no resolution rung guards against a misplaced mount.

A Rust local is in scope only after the statement that binds it: `let report = report(2);`, `for x in x(..)`, `if let Some(x) = x(..)` and a `let .. else` block call the fn, not the new local (#765 PR D). A std expression macro that can introduce no item or binding (`env! option_env! concat! include_str! include_bytes! cfg! line! column! file! module_path! stringify! matches! compile_error!`, unqualified or `std::`/`core::`/`alloc::`) does not poison the lookup of the names after it, unless the repo can bind the spelling to another macro: a `macro_rules!` definition, or a `use` item that can bring a macro under it (a path rooted outside the repo other than the std item of that name, `use other::env;` and `use ext::anything as env;` included, or an in-repo `as <spelling>` alias of an in-repo macro, chains followed; an unaliased in-repo `use super::write;` of a fn and an in-repo alias of a fn taint nothing), or a `#[macro_use] extern crate` of a non-std crate anywhere (an unqualified spelling then; `std::env!` stays trusted). A glob import of a macro named like a prelude macro is rustc error E0659 and cannot occur in a compiling crate, so `use ext::*;` taints nothing. This census applies to the E2 list only: `TRANSPARENT_ARG_MACROS` keeps main's `macro_rules!`-names-only shadow set (a `use pretty_assertions::assert_eq;` must not stop call extraction repo-wide; main's alias hole on that list is #773). `thread_local!`, `include!`, user macros, imported or aliased names and every item-position macro still poison (an item-position `thread_local!` poisoning the fns after it is the largest recall loss, #771). The list is `NON_BINDING_EXPR_MACROS` (`call_graph/rust/macro_args.rs`), separate from `TRANSPARENT_ARG_MACROS` so call extraction does not move. Out of model (owner 2026-11-08, #772): three import-provenance forms under which a user macro reaches a listed spelling that the census still trusts: an external macro re-exported under another name and then aliased to the spelling (`pub use ext::make as bridge;` then `use crate::a::bridge as env;`), a named in-repo import of the spelling from a module whose only source for it is an external glob re-export (`pub use ext::*;` then `use crate::a::env;`), and an external crate whose name also occurs as an unrelated in-repo module spelling (`mod unrelated { pub mod ext {} }` then `use ext::env;`); none occurs on prism's tree or the Tier-A corpora.
A Python bare-name call is judged from its OWN lexical position, whatever function owns the record (`src/resolution/python/local_names.rs` and `local_names/extract.rs`, #1069): the facts are one scope tree per file indexed by source byte, so every copy of a call inside a nested function gets the verdict of the scope Python evaluates it in. The scope is found by syntax ancestry: the innermost function whose BODY holds the call (a nested definition's default, decorator, annotation, return annotation, class bases and keywords are evaluated in the enclosing scope, and a lambda or comprehension inside such a header is walked there), then a lambda or comprehension region around the call (a lambda default and a comprehension's first iterable belong to the enclosing scope), searched outwards through enclosing functions, never class bodies. If the nearest scope that mentions the name binds it by a parameter, assignment, `for`/`with`/`except .. as` including tuple and list targets, walrus or `match` target, or a lambda or comprehension variable, the call is a call of that local and gets no repository callee. If it binds the name only by exactly one nested `def`, the only target kept is that definition, identified by its function id (a decorated nested def is treated as the def, exactly as a decorated module-level def is: decorators are not modelled) (sibling closures, a module function of the same name and every other target drop; a site left with one true target becomes a certificate site); only by exactly one nested `class`, the call builds the class and gets no callee. A call directly in a class body keeps the earlier route (class-body lookup), as do calls in files with a non-ASCII identifier, and calls of a private (`__x`) name inside a class. At this scope step, a local import, a `global` declaration, two or more defs of the name, or a def beside a rebinding in the nearest scope that mentions the name keeps the earlier route (a known limit on #1069, pinned by `-known-limit` matrix rows); `nonlocal` defers to the enclosing function. This is a static-binding rule: a call through a local variable or parameter is not a binding of that name to a function whatever value it holds, so following a local alias (`f = original`, `def run(handler=handler)`) is not modelled (measured on the two Python corpora: no site C1 drops has a local that provably holds the dropped function).
The Python bare-name census drops cross-file candidates when its file never binds the spelling (`src/resolution/python/bare_import.rs`, #1087); that census keeps the ladder's outcome for other sites (same targets, kind and confidence). The rule applies only to a source call record whose call node's function child is the bare identifier with the call's spelling (a witness the census records per call node); a record the indirect or callback resolvers synthesize (`box.cb = relay` in another module, then `box.cb()`, a local alias, indexed dispatch) and every record without that witness keep the ladder's outcome at this step. The cross-file rung (R5) drops its Python candidates (`UnknownName`) when the caller's file binds the call's spelling nowhere, so the name is a builtin or undefined: the census covers every binding form in any scope (assignment, annotated and augmented targets with unpacking, `for` and comprehension targets, `with`/`except`/`case` aliases, walrus, `import` and `from` imports and their aliases wherever the module lives, `def`/`class`, parameters, `global`/`nonlocal`, `del`, type aliases and type parameters, and every identifier of a `case` pattern). The census is kept per file with the #1069 scope facts (`FileScopes::bare`). Inside a class the compiler mangles a private name (`__x`, not ending in `__`) to `_Class__x`, so a private name bound inside a class also counts under its mangled spelling for every enclosing class, and a private call lexically inside a class keeps the ladder's outcome. A file with a star import, a parse error, an identifier outside ASCII and U+00C0–U+00FF, a Python 2 `exec` statement, or ANY identifier token spelled `globals`, `locals`, `vars`, `exec`, `execfile`, `eval`, `__import__`, `__builtins__`, `builtins` or `__dict__`, or both `sys` and `modules` (each anywhere as an identifier token: a call, an attribute name, a keyword, whatever the formatting, grouping or comments around it), makes no claim for any of its sites. This token belt is conservative (`vars(obj)` and `obj.__dict__` also make no claim), not a model of reflection. Reflective writes are out of model, under the static-binding contract (runtime mutation and reflective writes are out of model for every rung): a write the caller's file does not spell, such as an alias of `globals` imported from another module or a name another module injects into `builtins` (`builtins.relay = relay` in `donor.py`, then a bare `relay()` in a file that imports `donor`); such a site drops (pinned by `known_limit_a_name_another_module_injects_into_builtins_drops`). Non-Python callers are untouched.

At the end of full Python resolution, what binding does the name at this call read? The nearest
function scope comes from `src/resolution/python/local_names.rs` and `local_names/extract.rs`. The
module's bindings and the rules for these call sites live in the constructor index
(`src/resolution/python/constructors.rs` and `constructors/name_reads.rs`). The filtered kinds
are `FreeSingle`, `FreeMulti`, `LocalDef` and `ImportQualified`. (1) An unqualified name with no
binding drops those kinds and `ImportMember` if the binding census is complete. If the census is
incomplete, for instance after a parse error or a mention of `locals` or `eval`, a builtin name
demotes the pool if it contains a filtered kind. (2) A class of the caller's file rules out the
same function candidates as a name with no binding when the declaration binds a class object.
The constructor rule answers separately for the initializer. (3) When only imports bind the name
and none can name a repository file, a standard library import drops the same kinds as rule 1 if
its top-level name is absent from the listing's module census. Otherwise, among the filtered kinds,
only targets outside the caller's file whose file name matches a last module segment survive. A
surviving match demotes the pool. `ImportMember` is exempt from that filter because the repository
can be installed under another name. A visible product write to an outside module member keeps the
earlier answer for that member. The census keys the write by its imported module and member spelling,
including imports under an alias. Test writes do not count for this rule.
(4) For an unqualified call whose imports are all potentially in-repository, only filtered targets
in the caller's file can drop. An unresolved route that might lead back keeps a same-file target and
demotes the pool. A direct import back keeps the earlier grade. A single proved named re-export
through a package initializer or an ordinary module keeps the grade of the proved definition and
drops same-file decoys. The proof checks route ambiguity, cycles and visible writes, and accepts an
undecorated definition or one decorated with proved `typing.final`.
(5) For `q.f()`, a proved class binding drops the same function kinds as rule 1 before checking for
an initializer. Both class-binding rules decline class header keywords and decorators other than
proved `typing.final` and `dataclasses.dataclass`, including keyword arguments to `dataclass`.
The qualified class proof uses module-level imports and can decline for star imports, namespace
packages or unrecorded scopes. A qualified constructor link requires an empty ladder result or
an `ImportQualified` pool and can fail for a base outside the repository. (6) An indirect
`FreeSingle` candidate from `x.f = g` with a target in a test file is demoted for a product caller.

(7) A source call `m.f()` gets one Exact target when a direct import binds `m` to a
repository module and that file itself has one undecorated module-level `def f`
(`constructors/module_calls.rs`). The import may be `from . import m`,
`from .. import m`, `from a.b import m`, or `import a.b.m as m`. It must be
unconditional and precede the call in the calling module or in the same function
body. A competing binding or a local shadow prevents the proof.

Exact means that under Python's standard import of the repository's files, with
the writes visible in the loaded source, the attribute read by the call is bound
only to that definition. As for constructors and class methods, the proof does
not model alternate import machinery (`sys.meta_path`, path hooks, changes to
`__package__`, or `__path__` changed through `globals()`, `exec` or a star
import), replacement of `__code__` or a module's `__class__`, native code, or
writes from fixtures, `conftest.py`, or helpers in another test file.
The writes of another file are read as the rules for classes read them: an
assignment, `del`, `setattr`, `delattr` or `patch` on a name that an import binds
to the module. A write through a module that a third file holds, through
`sys.modules`, a call result, a parameter or a container, and a search path
changed from outside are not seen (#1420).

1. **Loading.** Every enclosing package from the repository root must have a
   loaded `__init__.py` with a stable `__path__` and no module registry access.
   An initializer that is only loaded may use its own namespace or star
   imports. The constructor route checks competing files for the full target
   module path.
2. **Package attribute reads.** `from a.b import m` reads `m` on `a.b`.
   `from . import m` reads `m` on the resolved relative package.
   `import a.b.m as x` reads `b` on `a` and `m` on `a.b`. At each of those
   reads, star imports, a module-level `__getattr__`, a competing child
   binding, or a visible or dynamic write that may change the child or the
   hook prevent the proof. A computed `setattr` or `delattr` name or access
   to a module dictionary through `m.__dict__` or `vars(m)` can affect any
   name in that module.
3. **The target module.** The file must bind the name to one undecorated
   module-level function. Star imports, dynamic namespace access,
   `__getattr__`, and visible writes can make that binding uncertain. An
   import of a same-named child can replace a package function.
4. **The calling file.** The import must bind the receiver at the call.
   In the calling file and the packages whose attributes are read, uses of
   builtin `globals`, `exec` or `eval` prevent the proof. A direct argument-free
   `locals()` or `vars()` call counts at module or class scope. In a
   function it exposes that function's namespace. Imports of `sys`, `builtins`,
   and members of `builtins` are recognized by name throughout the file, including
   aliases and names rebound elsewhere. Reading `sys.modules` or importing
   `modules` from `sys` counts as registry access. Using an imported `sys` or
   `builtins` module as a value counts as an escape. Attribute reads are checked
   by name, as is a first call argument followed by a plain string literal naming
   a harmless attribute. A test file's own writes count for its calls. Writes in
   test package initializers count for both the calling and imported files they
   enclose.

Bare calls, function re-exports, decorated functions (including proved
`typing.final`), and multi-attribute calls such as `a.b.m.f()` keep the existing
resolution. The proof follows repository-root regular packages and does not infer
packages installed from below `src/` or submodules loaded only by another file.

The module check uses the repository listing, including files outside the loaded set. It looks for
the dotted module or module plus imported member from the root or a folder without `__init__.py`,
and for nonstandard modules also from folders above the caller. Membership keeps a route open.
Proof of a re-export requires the relevant parsed files. Without a listing no import is classified
as outside, and relative imports are treated as potentially in-repository. ASCII and Latin-1
identifier letters in U+00C0–U+00FF can be read by spelling because they already have their NFKC
form. The older local-name verdict still requires ASCII identifiers, so same-spelled nested
definitions can remain ambiguous in a Latin-1 file. The range also contains the symbols × and ÷,
which Python excludes from identifiers. Other
non-ASCII identifiers still make the scope read decline. Assignments, star imports, names installed
through `global` or by other product code, class-body calls, mangled spellings and calls in a
lambda or comprehension outside every function keep the earlier behavior when that region binds
the called name, including a walrus in a lambda body. A `try`/`except` import with
one outside branch, a decorator in a class body inside a function, and receiver calls on a rebound
`self` remain limits.

Known limits of the name read:

- A script run from its own package folder can import a sibling with a standard library name.
- A re-export can be missed when the import root is outside the caller's ancestor folders.
- A comprehension’s first iterable uses the enclosing scope. The fallback for unrecorded scopes
  can treat it as though it sees the loop target.
- Computed writes to an outside module or writes through an assignment alias remain outside the
  member-write check.

A Python overload signature stays in the function inventory and leaves the callable view
(`src/resolution/python/constructors/overload_stubs.rs`, #1087). The decorator must read a
direct import of `overload` or its module from `typing` or `typing_extensions`. Aliases count.
A later implementation of the same name must appear directly in the same lexical scope.
A called decorator, ambiguous binding, repository module with the library name, or visible
write to the library's `overload` leaves the definition callable. In any ancestor folder,
including the repository root, an opaque directory with the library name blocks filtering,
as does a module or package initializer with that name if it is compiled, has no parsed
module, or contains the word `overload` or a star import anywhere.
A class inside a function keeps its earlier behavior. Declarations without an implementation,
such as protocol signatures, remain available. The constructor proof still counts every
`__init__` declaration.
An import, local name or `self` lookup can select the same implementation as it would without
the signatures, with the same limits for subclass overrides, names replaced after import,
and decorators on the implementation. Other decorators alongside `overload` on a signature
are ignored. The receiver fanout cap and the bare cross-file spelling lookup still count the
signatures. A proved named re-export can select the implementation with certainty when
the bare cross-file pool has exactly one candidate after removing certified stubs and
before filtering by language family.

Full resolution removes the candidates of a Python call `x.prop(..)` that prism classifies as property accessors (`src/resolution/python/accessors.rs`, #1133): Python reads `x.prop`, which runs the getter with no argument (or takes a cached value), and calls what it returned, so a class-owned `def` decorated `property`, `cached_property`, `cache_readonly`, `classproperty`, `abstractproperty` or `hybrid_property` (last segment, any place in the stack) or `@x.getter`/`.setter`/`.deleter`/`.expression`/`.comparator`/`.update_expression` with `x` ending in the decorated name leaves every candidate pool after the ladder, with no promotion and no later rung; a site left empty drops as `PythonAccessor` (`dropped_python_accessor` in `nav call-stats`). The attribute it reads is recorded as below. `ex = property(_ex)` and an in-repo decorator that wraps `property` are not recognised.
Python reads and writes of an accessor (`src/resolution/python/attribute_access.rs`, `class_slots.rs`, `class_lineage.rs`, #1133) become nav-only records: `property_access` for `o.x`, also as the called attribute of `o.x(..)` or inside a target (`o.x[k] = v`), and `property_write` for `o.x = v`, `o.x += v` and `del o.x`, each pointing to a definition prism classifies as an accessor of that role. A cached value can satisfy a read without running the getter. A record belongs to the innermost indexed function whose body contains the site, once per site and accessor; in a lambda body, in a class body, and in a nested definition's default or decorator only called attributes are recorded, for the enclosing function. The class of `o` comes from the evidence method calls use (`self` in an instance method, an annotated formal, a constructed local, the last two through a proven import too; an outer function lends its evidence while no scope in between binds the name). The evidence is about one binding of `o`: where another one can reach the access, whatever its form (an assignment before it, in the same statement or in a loop around it, an import, `del`, a capture, a walrus in a nested default, a walrus anywhere in the statement, a comprehension or class body that binds the name, `global`, `nonlocal`), nothing is Exact: a rebound `self` reads the accessor of its class as NameOnly, any other receiver is unknown. The class body is read top to bottom through definitions, assignments and literal `__slots__` (last binding wins, `@Base.x.setter` copies the other roles of `Base.x`, differing branches leave several objects; a `__slots__` that is computed or bound twice can hold any name; after `coords = tuple`, where `tuple` is an accessor of the body, `coords` is not known: a second name of an accessor is not followed); any other statement that binds or deletes the name leaves the answer open, and a branch that leaves it unbound adds what the base holds. Then one same-file base is asked, also when the header has a keyword such as `metaclass=`, but not for a receiver whose class is reached through an import. One accessor of the role is Exact if nothing else can fill the slot (a stub or a value on another path makes it NameOnly); several are NameOnly, and so is a read where the class or a followed base defines `__getattribute__` (with several bases, or a base in another file, it is not looked for). Exact is the binding by the declared class, as for a method call: an object of a subclass can run its own accessor; where the hierarchy is known, a typed receiver keeps those getters beside the Exact one as NameOnly, `self` does not. A class that binds the name to something else (`x = ..`, a `def`), stores `self.x` with every base in the file and none holding `x`, or has no bases and no `metaclass=` or `**kw` in its header, settles the access without an edge (counted for plain reads in `property_access_settled_without_accessor`); `__getattribute__` in the class or a followed base keeps it open, and so does `__getattr__` for the last two. At a receiver other than the method's own `self`, a settled plain read still keeps as NameOnly the getters of its subclasses, those of the classes above it where it only annotates the name (`x: T` binds nothing) and a base is not known, and all for a class with `Protocol` as a direct base, provided the name has at most three getters in the repository. Subclasses are found by base name, through import aliases, relative and star imports, dotted names, assignments and renaming re-exports; a computed base counts as any class. So does a name that the module it is imported from does not bind, if that module has an undecorated `def __getattr__` (or `async def`) at its top level, or if the import is relative and the module is not found or has no `import *`. An `import *` is followed, and counts as any class if it names a relative module that is not found. Otherwise such a name counts only as itself. Of a module are read: classes, imports, `x = Base`, `import *` for a name the module does not bind itself, and an undecorated `def __getattr__` (or `async def`) at its top level (any name it does not show). Not read: a module `__getattr__` that stands under an `if`, is decorated or comes from another module, and a star import that replaces an earlier binding. A class of the repository that is itself named `Protocol` counts as the protocol base. The getters kept beside a known class are those of the older rule, `@property` and `@cached_property`: a subclass's `cache_readonly` is not among them, nor is a getter that a subclass gets from a sibling base. A known class that leaves the question open gives `self` nothing and any other receiver the older rule. An unknown receiver keeps the older rule, and so does a class receiver (`cls.x`, `C.x`), beside its Exact edge to a `classproperty`: a plain read goes to every `@property`/`@cached_property` of the name, at most three, NameOnly; a write, a called attribute or a read inside a target gets nothing, so a metaclass property or a class-side hybrid can execute and go unrecorded. Limits: a quoted annotation is unknown and no base beyond the first same-file one is followed, both as for `o.m()`; `@y.setter def x` with another name than `y` is an ordinary method; a descriptor class written by hand (`__get__`) gets no edge; `__getattr__` run because a getter or an unset slot raises `AttributeError`, a member replaced by `__setattr__`, `setattr`, a class decorator or a metaclass, `@dataclass(slots=True)` over a property of a base, `@staticmethod` over `@property`, a private name (`__x`) looked up through a subclass and names equal only after NFKC are not seen.
Import-qualified `pkg.f()` narrows by file
stem with no permissive fall-through (a Go `q.F()` by import identity, below); `Class.m()` binds
when the qualifier is itself an owner key; unqualified calls prefer a local free
definition, then Java/C++ implicit-`this`, then cross-file free functions
(methods excluded — a method needs a receiver; a Python caller can lose them, above; from a caller parsed as JS/TS/TSX, every
cross-file `free_single` hit reports NameOnly with the same kind and target, never dropped
(#891): a name match is no binding proof between JS files. The demotion changes only the
reported call-resolution grade (`CallGraph::reported_confidence`, `src/resolution/free.rs`): the
public resolution, the navigation score and grade of the call edge, the `call-stats` grade
counters, the CPG Call/Return edges (and CHA override edges minted from such a hit,
`src/cpg/free_single_cha.rs`) and the confidence of review findings that come from the call
edge's own grade. Every DataFlow edge and its label (an argument edge stays `exact`), Step 5b,
Step 5c, argument-follow, guards, props and every walk decision are main's: the CPG decides by
the binding grade (`resolve_call_site_binding`, main's Exact). Labelling the data-flow edges of
demoted calls is left to a later slice that carries the grade on each edge. The Exact-only
slice algorithms (barrier, spiral, 3-D, vertical) no longer follow these calls; see `js-ts-known-gaps.md` §1.3); unknown-receiver `x.m()` uses
**P6-lite** syntactic receiver typing behind a swappable `ReceiverClassifier` seam
(`resolution.rs`, `legacy ↔ expanded`): Rust/Go typed params + constructor locals,
plus Phase-IP PR-2's Go type-assertion (`x.(Module).M()`) and `var`-declared
(`var r Runner`) receivers, with a std-wrapper peel list and shadow-bail; recovered
receivers route through the existing `owner_lookup → interface_impls → drop` ladder
(recover-and-route — recovery is syntactic, routing decides interface-vs-concrete).
It otherwise demotes a single in-repo owner / drops a multi-owner collision (the
precision floor); module-qualified free functions fall back to file-stem matching.
The relative candidate list `js_ts_relative_module_candidates` serves import-member, re-export and
namespace resolution and the class-identity consumers (receiver typing through an imported class,
imported props types). It keeps a specifier's existing list when it has one; otherwise a literal `.js`
path that is not indexed finds the same-stem `.ts` then `.tsx`, `.`/`..` find the directory index, and
`//`, `/./`, `/../` segments are normalized within the repo root. Import-forwarding uses it for
`./`-spelled specifiers and refuses the bare `.`/`..` forms; the tsconfig `paths` lane keeps its own
rules; a namespace import whose module only this fallback finds and whose proof fails stays NameOnly.

Relative named and default imports use the two-hop export table first. An unambiguous answer from
that table stands, including when a competing star reaches beyond two hops. A paths snapshot can
add a source-backed callable whose name was left unresolved by the two-hop limit. The four-hop
walk requires a uniquely selected relative file at the import and each re-export, and it refuses
unread stars, blocking claims and conflicts. Branches must agree on the exported binding, so a
default expression and a live export of its operand cannot corroborate each other. Named type-only
exports claim their names before stars. The project paths and certified alias tables use four hops
and require the star closure to be readable.

JS/TS module routes (js-modules slices 0 and 1a and package entries, #352, `src/resolution/js_ts/routes.rs` and `routes/`) compute, for
every import binding prism records in a JS/TS/TSX file, one route for its specifier (a specifier with no
binding, such as a side-effect or dynamic import, has no row and no verdict). The table is positive: it lists
what is proven to resolve, and every other shape is `Unknown` with a reason, which is unproven, never external.
`File { file, proof }` with the `relative` proof is rule F (the `alias` proof is certificate A and `package_source` certificate E, below). `File` names the file that runs; a
`.d.ts` describes it and never competes (TypeScript may stop at the declaration, which holds no callable).
Exactly one candidate among the path with a source extension, its emitted-name substitution and the path plus an
extension some profile adds (never `.cjs`/`.cts`; an added `.mjs`, `.mts` or `.jsx` beside a directory index is
`route_ambiguous`). Files on disk that prism does not index compete: `x.json`/`x.node`/an extension-less `x`
where Node reads them first, and platform variants (`x.native.ts`). A file beats the directory index only in the
same file family and with no `package.json` in the directory; `.`, `..` and a trailing `/` read the directory
only; a lone declaration file is `declaration_only`. `moduleSuffixes` or a second `rootDirs` entry in a config
of the importer (`module_suffixes`, `root_dirs`), a `browser` map naming the file (`browser_map`) and a
directory prism could not list (`inventory_incomplete`) refuse.
`InRepoPackage { dir, reason }` is certificate P: a unique in-repo `package.json` of that name in a complete
inventory, matched by the nearest workspace manifest (`workspaces` or `pnpm-workspace.yaml`) and linked by the
nearest `package.json` that declares it, a member or the root, under the package manager read beside the
manifest (`routes/manager.rs`): `workspace:*`, `^`, `~` or a range (not under npm or yarn 1;
`workspace:<other>@..` is `link_alias`), and D's own path after `workspace:` under pnpm only; a path to D:
`file:` under npm only (yarn copies the folder, pnpm hard-links its files), `link:` under yarn and pnpm,
`portal:` under yarn 2+; `*` or D's own version bare or behind `^`/`~` under npm, yarn 1, yarn 2+ (unless
`enableTransparentWorkspaces: false`) and pnpm only with `link-workspace-packages`; undeclared under npm, yarn 1
and yarn 2+ `nodeLinker: node-modules` without hoisting limits; or self-reference (D's own manifest nearest,
with `exports`). Under Plug'n'Play the importer's own `package.json` must declare the name. An unknown or bun
manager proves only `workspace:*`, `^`, `~` or a range in the importer's own `package.json`, and self-reference.
Every other shape is `link_unproven`; an `overrides`/`resolutions` entry naming the package is
`pkg_declared_elsewhere`, and a `pnpm-workspace.yaml` that could hold an `overrides` key outside a closed YAML
subset (plain or simply quoted keys; a block of `key: scalar` lines or a one-line flow map) is `override_unread`
(P and N).
Certificate E (`routes/entry.rs`) names the file behind one `exports` key: `File` with the `package_source` proof.
It reads `NAME/SUB` when the package's `exports` is an object whose keys all begin with `.`, the value at the key
`./SUB` is one string `./PATH`, and there is no `publishConfig.directory`. The two paths must have plain
segments, with no wildcards, traversal, escapes or `node_modules`. PATH must be an indexed `.ts` or `.tsx`
source file exactly as written. E checks the plain path `D/SUB`, its index and its `package.json`.
It checks JS and TS source and declaration extensions, `.json`, `.node`, and the source variants
`.web`, `.native`, `.ios`, and `.android`. The source's own `.d.ts` twin is harmless.
The other rivals include manifest leaves, installed copies, ambient modules, the Classic walk and
`browser` maps. E requires authority for configurations that can govern the importer and checks
matching `paths` keys across captured configurations for a possible different target.
E asks the bundler and test-runner tables the snapshot reads. A matching entry elsewhere refuses if its
value is unread or can replace the specifier. Computed keys are a counted limit above the importer.
A claim by a governing TypeScript config or a table above the importer keeps its existing answer.
When the base route is `InRepoPackage`, E can replace `entry_uncertified` with `entry_no_source` (no
eligible source as written), `entry_ambiguous` (a rival at the plain path), `entry_conflict` (another
route), or `entry_config_option` (a governing config lacks authority or may redirect the name).
E keeps `entry_uncertified` for the bare name, a package without `exports`, conditions, arrays, `null`,
wildcard and folder keys, `publishConfig.directory`, and a repository without a TypeScript config.
An ESM named or default import binds through a `package_source` row as through a certified alias (below), with
the same export table and the applicable limits counted. The `super.m()` walk follows a relative re-export to the first
indexed file, so it does not take a `package_source` row and keeps the answer it had without one.
`External { builtin | dependency }` is certificate N: the nearest `package.json` that declares the name does so
only with registry versions (a closed list: semver range, dist-tag, `npm:`, `catalog:`, `patch:` of one);
`@types/<name>` counts only when nothing declares the name. An override of it must be a registry version too. An
npm `$name` override counts as the spec that the install root (npm's lock file or `packageManager`, and the
workspace manifest if there is one) declares for `name` in any of its four dependency maps. No entry, entries
that disagree, an entry that is itself a reference, another manager or another directory is `override_unread`, and
so is a top-level npm override that changes the spec of the root's own dependency (npm: `EOVERRIDE`).
Competing claims come before P and N: a TypeScript config that can govern the importer (`tsconfig*.json` or
`jsconfig*.json` above it, or one whose `include`/`files` reach it) and claims the specifier or cannot be read
goes to certificate A alone, and a relative import under a config that cannot be read gives `alias_may_claim`; `declare module`
gives `ambient_claim` (a `*` pattern refuses N only); TypeScript's Classic walk finding a file above the
importer `classic_candidate`; a bundler, jest or babel config above the importer, under a file name listed in
`routes/bundler.rs`, whose TEXT names the package in an alias table it reads `bundler_alias`, and one that
cannot be parsed `bundler_config_unread` (never executed). The tables read are the value of a key or variable
named `alias`, `moduleNameMapper`, `resolveAlias`, `extraNodeModules`, `fallback` or `_moduleAliases`, an
assignment through one, and the first argument of a call named `alias`. N also refuses `builtin_collision`.
Known limits, assumed and not refused: a base config outside the repository claims nothing (counted,
`alias_external_parent`); a bundler alias whose name is computed (counted, `bundler_computed_alias`) or added by
a plugin or an imported file, and one that maps a relative specifier; bundler alias forms not read, for which
the package stays `External` or `InRepoPackage`: `Object.assign` onto a table, webpack-chain `.set` and
`.merge`, `.push`/`.unshift` onto an array table, `addWebpackAlias`, `mix.alias`, `resolve.modules`, babel's
`root`, a config not above the importer, and config names not listed (`webpack.common.js`, `webpack.dev.js`,
`webpack.prod.js`, `webpack.mix.js`, `vue.config.*`, `quasar.config.*`, `.umirc.*`, `gatsby-node.js`,
`.storybook/main.*`); TypeScript's substitutions `x.jsx` to `x.ts` and `x.css` to `x.d.css.ts`; the installed
tree (a registry copy nested below the root link, home-directory or environment settings of a package manager);
a config of another file name used only on a command line; an importer that joins a program only through another
file's import; an off-chain config that does not parse; `.mts`/`.cts` files (not indexed, they only compete);
other extensions (`.vue`, `.css`) and case-folded names; caches marked `CACHEDIR.TAG`. Resolver profiles
covered: Node ESM and CommonJS, TypeScript `node10`, `node16`, `bundler` and Classic; profiles that name
different files refuse, a profile that names nothing does not.
Certificate A (slice 1a, `routes/alias.rs`; contract and closed reason list in the module docs) names the one
indexed `.ts`/`.tsx` file a tsconfig `paths` key maps a specifier to, for every config above the importer
(included or not) and every module mode, or refuses with one reason: `alias_specifier_form`,
`alias_config_unread`, `alias_config_external_parent`, `alias_config_option`, `alias_target_list`,
`alias_key_tie`, `alias_base_url` (claimed by `baseUrl` alone), `no_file`, `alias_nearest_silent`,
`alias_configs_disagree`, `alias_candidate_uncertifiable`, `alias_candidate_ambiguous`,
`alias_target_dir_manifest`, `alias_declared_dependency`, `alias_classic_candidate`,
`alias_package_conflict`, `ambient_claim`, `ambient_unread`, `alias_bundler_conflict`,
`alias_bundler_unread`, `browser_map`. A repository package that a manifest above the importer declares counts only when
certificate P proves the link (else `alias_declared_dependency`); an undeclared one keeps the edge unless a copy
is installed. Bundler tables are read as text (`routes/bundler/values.rs`), never executed. EVERY entry the text
spells that some tool matches must name the certified file or nothing on disk; another file is
`alias_bundler_conflict`. A table is read completely when it is a literal, a `const` used for nothing else or a
conditional of these. One with a spread, a call, an import, an assignment, or a value or regular expression outside
the closed lists is `alias_bundler_unread` when a spelled entry matches the specifier or the unread text spells it;
otherwise the edge stands, and `bundler_computed_alias` counts it when the table has a part whose names the text does
not spell. A part no reader follows (the table handed to a variable or a call, `??=`, `alias({ entries })`) refuses
only when nothing else in the same file is counted that way; some forms are not seen (`js-ts-known-gaps.md`). An
unread `package.json` above the importer refuses. So does a
matching entry whose `<rootDir>` is not known (`projects`, a spread that may set `rootDir`, a second mention of
`rootDir`), or whose value has no extension while a file of a configured one (`moduleFileExtensions`,
`resolve.extensions`; from a list that is not a literal in place, `.json` and every string of the file that could be one) stands
beside the certified file. The table of the tools' rules is in
`routes/bundler/alias.rs`.
An ESM named or default import without a merged `Project` row then binds through the row
(`PathVia::Certified`, `resolution/js_ts/path_modules.rs`; kind `import_member`, Exact), with an export table
that follows only relative hops whose target, a `.ts` or `.tsx`, is the one occupant of every form of the path
(other source extensions, the directory `index`, a `.json` a resolver reads before that directory, and
`.web`/`.native`/`.ios`/`.android` variants compete; a `browser` map refuses); namespace imports, `require`,
argument following and the props of an object literal still refuse a certified alias. The props of a JSX element
are bound through one (#1256, `resolution/js_ts/certified_props.rs`) when the element has no qualifier, no
bundler table elsewhere maps the name to another file, the export is not wrapped and passed no unresolved star,
and the certified file names the member itself, once: as its own declaration (the file is then the target's), or
as one relative `export { X } from "./X"` or `export { default as X } from "./X"` of the target file's own
declaration. A star, a second hop, an import that is exported again and every type-only form do not. The other
recorded limits (`bundler_computed_alias`, `alias_reference_output`, `alias_types_uninstalled`) do not refuse the
props: they are limits of the call they follow. Relative imports through the older lane do
not have these checks (known limit). Loading asks the table for every import it answers, namespace and type-only
ones included, and follows those hops, so the snapshot topology covers each path an answer depends on.
Counted in `js_module_routes`, admitted although a program may
name something else: `alias_reference_output` (the file or its terminal lies in a referenced project),
`alias_bundler_elsewhere`, `alias_types_uninstalled`, `bundler_computed_alias`; `alias_merged_refused` counts
merged rows the certificate refuses. A checkout with built packages, or one below a directory that has a
`node_modules`, gets fewer edges. The certificate's known limits that no counter shows are listed in
`docs/features/language-coverage/js-ts-known-gaps.md`, section 2.
Apart from those imports, and the `bundler_elsewhere` that the props of a JSX element read, no resolution decision reads the table: the call-graph build stores it after `apply_js_paths` as
`CallGraph::js_module_routes` (lookup `CallGraph::js_module_route(importer, specifier)`; a live router is
`JsModuleRouter::new(&snapshot, &indexed).with_ambient(..).js_module_route(importer, specifier)`; cleared by
`remove_files` and `merge`), and `nav call-stats` counts it per import binding under `js_module_routes` (class,
proof, external kind, refusal reason, link proof and manager, the census specifier class), a key present only
when the graph holds a JS-family import binding. Every input (manifests, lock-file heads, `.yarnrc.yml`, the
`.npmrc` settings read, bundler and extended configs, listing completeness) joins the snapshot topology as
`js_paths_module_routes`, only for a repository with JS-family sources. A route also asks whether files of any
other name exist, so a full cache hit is kept only when no file or directory name changed since the table was
built, or when the table computed again over the current names is the same
(`CallGraph::js_module_routes_current`); otherwise it is a miss. Consumers: track js-calls (the non-relative
module step, `iq_external_specifier` drops only on `External`) and lane 9 argument following.
Language-family admission (`src/languages/family.rs`, `ResolutionOutcome::retain_family` in
`src/resolution/free.rs`; {C, C++}, {JS, TS, TSX}, every other language its own family) is
removal-only: the rung, kind and confidence come from the unfiltered pool, then targets in another
family than the caller are dropped, a pool left empty refuses with no later rung consulted, and a
filter never promotes (a multi-owner NameOnly pool left with one target stays NameOnly with the
same kind). Free-function pools filter inside their rungs; method rungs (R1, R3b, R4b, self and
receiver-variable owner lookups, recovered receivers, R6) share one admission on the public full
resolution (`resolve_call_site_full`). `resolve_call_site_candidates` is the unfiltered view. Every binary root of a workspace member with in-repo `[dependencies]` (explicit `[[bin]]` paths, else `src/main.rs`, `src/bin/*.rs`, `src/bin/*/main.rs`; bin-only members included) is keyed with those dependencies under their in-source names (`Builder::finish`, `RustCrateConfig::member_bin_roots`, enumeration shared with `binary_library_deps` in `repo_loader/bin_roots.rs`), so `prism::m::f()` in `crates/prism-review/src/main.rs` resolves like the same path in a library file; a dependency named like the member's own library is keyed for neither, `build.rs`/`tests/`/`examples`/`benches` roots stay unkeyed (they also see unparsed build/dev dependencies), `autobins = false`, a `[[bin]]` with its own `edition` and the 2018+/uniform-edition gate still exclude, and a result in such a dependency refuses when a block or callable scope binds the path's first segment in the type namespace (`resolution/rust/bin_dep_guard.rs`; #768). `#[path]` placement for these entries is rustc's (#765), with no guard of their own. The `T::m` owner-pool fail-open in `rust_authoritative_nonself` is inherited and unchanged.

Navigation maps confidence to `score` (Exact 1.0 / NameOnly 0.6) with a
`Reason::Resolution` and a `Collision` warning when same-name receiver sites are
dropped. Phase-IP type-confirmed dispatch has **shipped** Go embedding promotion
(#95) and Go interface satisfaction (#96); remaining gaps (spec §2.4): Python
inheritance, field/return-typed receivers (the S3.1 struct-field-index candidate),
cross-package concrete-asserted keys, and package-level `var` receivers.
`prism nav call-stats --repo <dir>` reports the resolution-kind histogram and drop
classification; `prism nav interface-manifest --repo <dir>` emits the PR-2 in-scope
interface-dispatch manifest (the §8a denominator for the precision gate report).

A Go `q.F()` call resolves by the import its file really holds, never by a file stem or a directory's base
name (#1088 PRs 1c and 1g; route `src/resolution/go/import_route.rs`, class
`src/resolution/go/import_identity.rs`, index `src/call_graph/go/import_index.rs`). The qualifier must be an
import of the file at that site (`binding_at`; `import "C"` is never a repository package). A directory's
import path is the module path of its nearest enclosing `go.mod` (the `module` line as written, `/vN`
included; nothing for `module std` with a `cmd/go.mod` declaring `module cmd` beside it, which is the Go
distribution) plus its path below that file, and an import names the directories whose import path EQUALS its
own. One such directory with one function `F` among the files the caller can see (non-test files; `_test.go`
files only for a `_test.go` caller of that directory; `.go` and `_test.go` are matched by case, as Go does)
is one `Exact` edge. Two directories of one import path, or one function beside a `var` or `type` of the
name, are `NameOnly`. Two or more functions `F` in one directory are build alternatives, of which each build
compiles one: every one is a `NameOnly` edge of kind `build_alternative`. The caller's own build decides
first: when a declaration of `F` can be compiled with the caller's file, a file that cannot
(`go_builds_together` in `src/resolution/go/build_profile.rs`, the reader of the bare-call rung, finds no
build that satisfies both build lines and file names) is no part of the package for it, neither its
declaration nor its package clause. So a `linux` caller of a `linux`/`windows` pair has one `Exact` edge, in
a review too when it did not load the `windows` file. The builds considered: GOOS, GOARCH and `unix` have the
values of one platform, and a build that passes a platform name through `-tags` (`-tags=windows` on linux) is
out of model; every GOOS/GOARCH pair counts, supported or not, and every other tag is free (`cgo`, `race`,
`gc`/`gccgo`, release and architecture feature tags; `boringcrypto` is `goexperiment.boringcrypto`), so an
alternative that no real build combines with the caller can stay. A constraint prism cannot read, one of more
than eight other tags and the `cgo` need of an `import "C"` file exclude nothing, and a single declaration is
never excluded. Known limits: a file that no build compiles (`g_windows.go` with `//go:build linux`) stays an
alternative for an unconstrained caller, and a byte-order mark hides a file's constraint. File names are read
as go/build does, up to the first dot (`v1.x_linux.go` is unconstrained, `z_linux.pb.go` is for linux). No
directory drops the site: as `import_external` when the repository has a function named `F`, else as
`unknown_name`, like any name it does not have. A directory without a function `F` drops it as
`unknown_name`, and one whose `F` is in a file outside the graph as `import_outside_graph`
(`dropped_import_outside_graph` in `nav call-stats`). The default name of an import is the package clause of
the directory, never the path's last segment, and is proved only when every non-test file an importer can get
carries it. A file read as `package documentation` is part of no package (go ignores it), and one read as
`package main` only of the package that its own external test (`package main_test`, in that directory)
imports; so a `lib_test` file importing its own directory beside a `package main` generator is Exact. A file
with a parse error counts as a possible part of the package whatever its clause, so a damaged `package main`
or `package documentation` file can keep a right edge at `NameOnly`. An aliased import of a directory with
several other clauses is `NameOnly` too. Files go ignores by name (`_x.go`, `.x.go`) declare nothing and hide
nothing. A `//go:build ignore` line alone proves nothing. A qualifier that no local, no package-level name of
the caller's package (any of its files) and no import with a known name binds is an external package whose
clause prism cannot read (`redis` of `"github.com/redis/go-redis/v9"`): the site drops with the reason of a
missing directory, and never reaches the receiver rungs for an unrelated type of that name; with a dot import
that may declare it (an exported qualifier the caller's package does not declare), or an unread file in the
caller's package, the ladder's edges stay as `NameOnly`, but with every premise proved not those its import
filter draws from the spelling of another import's path. A directory with no `go.mod` above it is only named
by the trailing segments of an import and is never Exact. Prism does not read `go.work`, `replace` or
`vendor/` for this: the in-repository package is the target of its own import path whether a given build
takes it from the workspace or from a published or vendored copy. A qualifier shadowed by a local at the
site, or declared by the caller's package, gets no edge from the ladder's import filter (`unknown_name`); its
receiver rungs are unchanged, and so are those of a qualifier the receiver scan proves a local in a file with
a parse error. A class whose premises are not all proved (below) makes nothing Exact and removes nothing: its
edges are the identity targets, those of other builds included, and the ladder's, all `NameOnly`. One case narrows all the same: where the only doubt is how the qualifier is bound (`binding_unknown`: a parse error in the file, a disputed line break, conflicting bindings), the class is `NameOnly` already and the declarations of builds that exclude the caller's file are left out of it (known limit; no occurrence known). A NameOnly
call publishes its Call, Return and argument edges as `nameonly/call_nameonly`, and the trace stops at it
(`BoundaryExited`, `not_exact`). Level-3 callback edges require an `Exact` call. Assigned return flow
requires a single `Exact` target or a pool of `Exact` Go interface dispatch bodies from at most
five declaring types. The sole target under the previous caller-visible method rules keeps
ordinary return flow if it is still present, even above the limit. Those rules require one
visible body per required method and include promotion. On calls through embedded interfaces
with several previous targets, a sole direct supplier can still keep ordinary flow.
Other targets use additive return flow within the five-type limit. Mixed grades
omit the return set.

The package of a Go type name `q.T` (a parameter, a variable, a field, a result) and of the call on the right
of `x := q.F(..)` is read the same way (#1088 PR 1d, `src/resolution/go/type_name.rs`): the one import of the
file that binds `q`, by alias or by the package clause of its directory, and the one directory whose import
path is that import's. So `caddy.Context` of `".../caddy/v2"` is a type of the root package, and two imports
with the same last segment are told apart. Two directories of one import path, or a directory with two
clauses, name no owner. An import without a directory makes the receiver external. Where a premise of the
call class is not proved (a partial build, an unread `go.mod`, a path with a `_x`, `.x`, `testdata` or
`vendor` segment, a lost file, a file of the package whose clause is not read, a path that `replace` leads to
a directory with another module line), the lookup by the spelled import map stays as it was. A syntax error
elsewhere in the file or in the package is no such premise: a type name has no nearer `q`. A doubt about
another import of the file does not count once one import is known to bind `q`: Go rejects a second. The
callee of the right side is a function of a package only where `q` is proved an import (or `F` is no local):
a method of the name does not count, and a local or unread binding gives no type. Every lexical binding
in a file with a syntax error is unread.
A receiver name has the type that its own declaration writes
(`src/call_graph/go/receiver_declaration.rs`): the lexical binder that classes `q.F()` (`binding_at`) names
the declaration the name denotes at the call, and another declaration of the name never gives the type. This
holds for a local of any spelling, one that hides the method's receiver or an import or is called `self` or
`this` included. Where no declared result of the call is selected and the evidence on it conflicts or is
uncertain, the lookup by the method's name is closed, unless the older scan finds the name bound more than
once in the function; a bare call of a local `F` leaves it open. A parameter, a named result, a `var`, and a
`:=` of `T{}`, `&T{}` or a package function call can give a type, in a closure too. A `range` variable,
received value, constant, index expression and call of a value give none. The spelling `x := NewT()`
gives a `T` only when a file of the directory declares a function `NewT` (the check
does not tell builds or an external test package apart); a local `NewT` gives none, and `var x = NewT()`
takes the spelling without the check. A local without a type is no import and no type: the method of a type
of the local's name is a guess (`NameOnly`), and only when it is declared in the caller's package or in one
the file imports (`src/resolution/go/local_name.rs`, #1157); so is the answer of the method's receiver for a
local that hides it. The name of a type switch has the clause's type for one form of call: the clause lists
one type, `T`, `q.T` or a pointer to one, that the repository declares by that name as a struct or a defined
type over a concrete one, and the call `x.M()` is of a method declared on that type itself, once. For every
other call in a clause of one type the name has none here: an alias, an interface, a type from outside the
repository, a generic, parenthesised, dot-imported or function-local type or one declared per platform and a
promoted method. A chain `x.f.M()` is read by the rule on written fields below. In `default`, `case nil` and a clause of several types it has the type
that the operand's declaration gives, if the operand is a plain name of a local
(`src/call_graph/go/type_switch.rs`). A type that prism cannot follow further (generic, external, or a
promoted method it does not find) closes the lookup by the method's name, for a named result as for a
parameter. An assignment, or a later `:=` that reuses the local, does not
change its type. A name that is no local has the type of the package-level `var`. A written type counts
alike in a single declaration and in a `var ( .. )` group (#1180). The base `b` of `b.f.M()`
is read the same way. Where the binder has no answer (a file with a syntax error), the older scan of the
function stays. Interface satisfaction compares the names in signatures without an import path by spelling,
but a name that both packages declare as a type of their own, no alias, is two types
(`src/resolution/go/satisfiers/supply.rs`): `http.Dir.Open` is no `fs.FS.Open`. In a signature the empty
struct type, one with no field between its braces, is read; a struct type with fields leaves the signature
unread (#1180). Known limits: an alias of a type under a version path is not followed; `x := &T[A]{}` has no
type and keeps the lookup by the method's name; a syntax error in the caller's own file drops the type of
`x := q.F()`, and beside an import of a version path the older scan can type a receiver there by a wrong
declaration.

A written field of the name of a type switch, `v.F.M()` or `v.B.F.M()`, has the type that the structs
write, in a clause that lists one concrete type (`src/call_graph/go/clause_field.rs`, #1257). The clause
type is a struct, a middle type is a struct, and the last type is a struct or a defined type over a
concrete one that declares `M` itself. Each is a `T` or `*T` that one declaration gives in every build of
the caller, without type parameters, in a package read in whole; the qualifier of a field's type is read
in the file that declares the struct, and an unexported field or method counts only in its own package.
The call then is `FieldTyped` with an `Exact` target, or it keeps the answer it had; a method value `v.F.M`
is registered for the same target. The answer is that of the same field on a parameter of the clause's type,
`func f(v T) { v.F.M() }`, with the limits which that one has (two methods of one name on one line share an
identity), or it is refused. A declaration in a file that imports `C`, or has an import that is not read
plainly, is refused here: the tag `cgo` can be set while cgo is off. Limits: the caller and all of those declarations belong to one module (a `replace` can take
another copy of an import path, and the module graph does not read a versioned one); no alias, no
promoted field or method, no interface field or method of one, no embedded field, no third field, and no
field of a type in another form (`**T`, slice, map, func, instance).

A call on an element of a slice, array or map whose type is written takes the element's interface
(`src/call_graph/go/collection_receiver.rs`, #1180): `xs[i].M()`, and `v.M()` where `v` is declared by
`v := xs[i]`, `v, ok := m[k]` or as the value variable of `for _, v := range xs`. The collection is a
parameter or a local `var` with a written type, or a path of one or two directly declared fields on
the method's receiver or on such a parameter or local. Its type is `[]E`, `[n]E` or `map[K]E`, and
`E` is a plain or qualified name of an interface of the repository with a certain implementer for the
method. `E` is read where it is written (for a field, in the file that declares the struct), so
another meaning of the name at the call does not change it. The packages of `E`, of the interface
and of every struct on a field path must be read, with one declaration in all builds of the caller.
The call then has the targets of `var m E; m.M()`. Every other receiver keeps the answer it had
from this reader: among them the first range variable, an assigned variable, channels, iterator
functions, integers and strings, type parameters, named collections, pointers to arrays, slice
expressions, variadic parameters, collections of collections, collections from a call or an
initializer, package variables, named results, promoted fields, fields of generic types, and
concrete, pointer or anonymous elements. A later reader (`element_value.rs`, below) answers
concrete elements, and more ways to an element that is an interface.

A call on a receiver of an interface type that embeds an interface of another package of the
repository has targets, for a field and an asserted value too
(`src/resolution/go/interface_methods.rs`, #1180). The reading by the package of the interface comes
first, and only where it gives the interface up (uncertain) is every embed looked up by identity: a
qualified name through the imports of the declaring file, a plain one in the package of the interface
that embeds it. Each method keeps its declaring package, which is part of an unexported name and is
where the names of its signature are read. For the outer interface and each embedded one, the
declarations that the caller sees are exact and dispatchable, ask the same and cover the caller's
builds; the package is read whole (a syntax error is allowed); and no file of its directory, of any
build or test, declares a type with the name of a built-in one. A method reached twice is one
requirement if Go sees one method. A cycle, a type set, a generic interface, a defined type, an alias
of a name, and a type of the standard library or a third party are refused, and then the whole
interface stays unread. An alias of an interface literal is read like a declaration. A receiver that
is the result of a method is covered too (below). A struct that embeds the interface has its own rule
(below, `x.I.M()`). Not covered: `error` as an embed. Known limits:
with a `vendor` directory beside a `replace`, prism reads the replaced directory only, so a vendored
copy that differs can make the wrong implementer certain. Declarations that give the same methods only
where builds pair up across two names are refused. An external test of its own package that embeds an
interface of its `export_test.go` is refused. What the matching of plain interfaces does not check
holds here too: which version of a module Go selects when a copy lies in the repository, the value of
a named array length, a package clause that differs from its directory in a signature, a built-in name
that the supplier's own package declares, and a supplier in a file that Go ignores.

The first binding of a declaration initialized by a single type assertion (`x := v.(T)`,
`x, ok := v.(T)`, or `var x, ok = v.(T)`) can take the written type `T` (#1180).
The binder checks the written type in the declaration's lexical scope, including enclosing
functions. For a concrete local, the selector must be readable and select the same body in
every build of the caller. Selection uses the resolved owner and follows a defined type's
underlying struct fields. The defined type supplies its own methods. Package-level
assertion initializers recover concrete types from the declaring file's imports and leave
interface assertions on the pre-#1180 path.

For an interface assertion, Prism asks whether one type selects the body and supplies
the asserted and operand interfaces in one build of the caller. A proved local target
is Exact and can contribute return flow. A disproved target is absent. Disproved is relative
to what the caller can see: a declaration in `_test.go` is invisible to a call in a file
that is not a test file, also where Go includes both in a test build (#1237). An unread
carrier or signature keeps a possible local target at NameOnly. If no local target
can be proved or the asserted interface cannot be selected, Prism uses the pre-#1180
answer. Direct assertions start from the pre-#1180 candidate set and remove a body
only when the proof rules it out. A write anywhere in the local binding's scope,
including in a closure or after the call, or taking its address discards the operand's
method requirements.
Channel receives and map lookups follow their existing rules.

For a local `x, y := F()` or `var x, y = p.F()` with no written type, Prism reads the result at the
name's position in the declaration. The call must be the sole right-hand expression, and the result
and name counts must agree. Blanks occupy positions, and grouped result names each occupy one slot.
The signature's file supplies the imports for the type. A dot-imported function needs one readable
provider, which a same-named declaration in the caller's package can hide even when that declaration
is outside the caller's build. Prism does not look up a bare type in a signature through a dot import.
Positional recovery excludes assignments with `=`, package variable initializers, generic
functions, and unnamed or generic types. An unread list gives no positional type. Visible declarations
must agree at the selected position, and the callee declarations and the selected type declaration must
each cover every build of the caller. A one-name declaration keeps any type the original lookup or
constructor spelling already gives it. The original `(T, error)` lookup also has priority for position
one, and a conflict in that lookup blocks positional recovery at every position.

A local initialized by a method call or a selector on a method's sole result can use the same
positional reader. The receiver needs a proved type and the selector needs a visible own or promoted
method, or a declaration from the receiver's interface or its same-package embeds (the second run,
below, reads further). The interface declaration supplies its result types. Where this finds no
receiver, the recovery runs a second time (`recover_method_result`, #1180), so a receiver that is
found keeps its answer. In that run, every method of an interface that is not reached through an
embed of a struct is read by itself, also where the reading by package is sure (it can miss an embed
that is another type in some build): what a method returns needs
only one of its declarations, because Go demands that every other one in the method set has the
identical type (`go_interface_method_origins`, `src/resolution/go/interface_methods.rs`). The walk
follows the embeds by identity and passes over one it cannot read (the standard library, a third
party, an alias of a name, a defined type, a generic one, a cycle), which can only hide the method.
The interface and each embed that answers have declarations that the caller sees which are exact and
not generic, loaded, and cover the caller's builds, with no type of a built-in name in the
directory; the method is found in each of these declarations; and an unexported method counts in the
caller's package only. Every declaration found is read, and they must agree. The last selector, on
the recovered receiver, needs the whole interface where it is on one (`go_interface_is_whole`, also
where the reading by package succeeds, which can miss a method of another build), and it takes
nothing anew through an embed of a struct. In a partial review, an embed whose package is not loaded
whole is passed over like any other, so the call is refused when no other path leads to the method,
or the package of the interface itself is not loaded whole. Known limits: a method that two embeds
give each in one build only is refused; so is a last receiver with two unexported methods of one
name from two packages; and two modules that declare one path, one of them unused, can make prism
read the wrong one, for a plain `g api.Getter` too (#1299). The bounded walk follows method results
through inner calls and local declarations. A package function can start the chain and does not
count as a method result. A written receiver type is screened where it was declared. The receiver
and each field hop need a complete package and coverage of the caller's builds.

A chain that starts at a package variable stops if an import of the file may bind that name: an
alias of that name, `import "C"` for the name `C`, a repository package whose clause is that name,
any dot import, or import facts that were not read (an unread or unusual path, a spec that did not
parse, a lost input or a damaged file of an imported package, an imported directory that was not
read, or a directory named only by trailing path segments). For replacements, only a proven active
unversioned `replace` into the repository stops recovery. An outside import with an unknown package
name, such as `testing`, is safe to pass over because Go rejects a package that declares a name and
imports under it (#1180). Recovery requires a complete package read, a nonlocal receiver, and
declarations that cover every build of the caller. The variable can be declared in a sibling of a
file with such imports. A review build reads a package
whole only if a loaded file of it has an unnamed or dot import, or a loaded file imports it, so it
can give such a chain no type where a full load does. The call on the variable itself does not use
this test, and gets no target where the variable is named like the last segment of an import path
of the file.

A third run (`method_results/settled.rs`, #1257) types a receiver only where earlier readers
found no type. The receiver is a method call, or a local whose `:=` or untyped `var`
takes exactly one method call, the name taking the result at its position. A step `x.M()` needs
the type of `x` to mean one declaration in every build. Where `M` is promoted, or the walk of the
runs above names nothing, the declaration comes from `go_promoted_result_method`: the same proof
the last selector of a promoted method takes (one `Exact` target that is not hidden in a test
file). A method the type declares, or a method of an interface, is read as in the second run; a
method of an interface embedded in a struct is refused. The chain starts at a package function, a
package variable, or a name read as for a field local, with up to two written fields after it; it never
guesses a type from a constructor's name, and a field after a method result is refused. Its depth
limit counts every method result, those read through locals too. The last type passes the same
admission as a field local, published as `ReturnTyped`.

Existing recovery takes priority. The final selector also needs a proved owner and supplier
files that together cover the caller's builds. Promotion uses the canonical owner through
aliases. Disjoint own methods can supply an intermediate result when their result types
agree. If they leave no single final body, or the final selector lacks proof, Prism keeps
the existing call resolution.
An unread package or competing signatures leave the result unknown. Function fields, method
values, generic or unnamed types, and cross-package interface embeds remain outside this recovery.

Coverage checks declaration files. A signature name or callee that binds differently across builds
beyond those checks can still give a partial answer. Multiple dot-import providers or an unread dot
import, equivalent types spelled through different aliases across builds, parentheses around the
call, callee or result type, and comments inside a selector or before a call can still leave targets
undiscovered, as on main. A declaration in a file that Go ignores (`_x.go`, `.x.go`) is not
visible to a caller in a file that Go reads (`go_ignores`, `src/resolution/go/owner_partition.rs`);
a lookup that does not judge visibility from the caller's file can still see it. Coverage can miss implications that depend on Go release tags (`go1.N`) or on architecture
feature levels such as `GOAMD64` and its equivalents on other architectures.
A caller without a constraint gets no type from a library that builds only with `cgo` or on one
platform, although its other builds cannot compile (#1220).
A method of an embedded type from another package can be passed over for a deeper method (#1169).
Calls on receivers with written types can still pick the wrong promoted method when an
unrelated type shares the alias's name, or select an override outside the caller's build (#1226).
An alias that shadows a predeclared type name in a build-specific file can also give interface
dispatch the wrong signature. For example, `type string = int` in a cgo file changes a common
interface's `Mark() string` to require an integer result in that build (#1220).

A Go call on an interface value (`src/resolution/go/satisfiers.rs`) has the method of every type that prism
finds to satisfy the interface as an `Exact` target (#1155). Whether some code makes a value of the type is not
asked: Go converts to an interface without a word in the source, and a type can be made by `new`, a composite
element, a zero value, a generic or `reflect`. Dispatch has no size limit. Prism checks each build
that contains the caller. Every required method needs one active declaration with the matching
signature or a proved promotion. The call keeps the bodies from builds that satisfy the interface.
When the build join exceeds its tag budget, a type with at most one visible declaration per
required method uses the previous caller-visible rule. A type with multiple declarations for a
required method stays out.
Go interface return flow counts declaring types toward its pool limit, so one type's platform bodies
share a slot. The build model uses file names, explicit build lines and the implicit `cgo`
constraint from `import "C"`. It treats optional tags as free within the tag budget and pairs
every known OS and architecture. Platform-varying aliases, embeddings and interfaces remain
outside this rule. Test-file implementers are visible only to tests of their package.

Concrete receiver calls use the concrete selector snapshot. Interface satisfaction also counts
methods promoted from embedded fields. Either `T` or `*T` can supply an interface value, so
satisfaction uses the pointer method set. A field or method of
the same name at a shallower depth hides a promotion, even if the method has a different signature.
Competing selectors at the same depth prevent promotion. An embedded interface supplies its methods
at one depth, including methods it inherits from other interfaces. Its methods can complete the
satisfier's method set, but the embedded value's dynamic type determines the body that runs.
The interface manifest and dispatch oracle identify each target by its method body's declaring type and location.
A call that selects a method on an embedded interface uses the satisfiers of that interface,
including implementers that supply methods by embedding.

For interface satisfaction, an unread named embed in a struct, such as one from the standard library
or an unloaded module,
can affect methods at its own depth and deeper. A promotion counts only if it lies strictly
above every unread embed. The embed's written field name can still hide a promotion at the
depth of the struct that declares the field. An embedded defined type supplies its own methods if its
underlying type cannot have fields or interface methods. A chain of uniquely declared definitions in
the same package can establish this. Other defined types count as unread at their embed depth. A promotion requires one build that includes the caller, the type
declarations along its recorded path, and the file declaring the method. The snapshot omits the
declaration files of aliases resolved along that path. If a selector outcome varies across builds
considered by the owner walk, or an embedded interface is missing a part in one of those builds, the
owner supplies no embedded methods. Methods the owner declares itself still count.
For a promoted method, array lengths in its signature must match as literals, as expressions
bound in the same package, or as references to the same imported constant. Prism uses the
signature declaration files and their imports for this comparison without evaluating constants.
A constant from a package outside the repository matches only when the import explicitly names the
package, so `[sha256.Size]byte` with a plain `import "crypto/sha256"` does not match (#1179).

The remaining embedding cases are tracked in #1179.

- An optional tagged method can suppress otherwise stable promotions even at a call in a file with the same tag.
- An owner snapshot or caller path above the build solver’s eight-free-tag budget supplies no promotion.
- The selector snapshot can miss promoted methods whose declarations vary by platform.
- For a defined type that is no struct, a struct with an embedded field, an outer type that embeds the declaring
  type, or a method signature that varies by platform, assertion admission compares method names and can keep a
  body on a platform where the value does not satisfy both interfaces.
- A declaration in a file Prism did not read, such as a file over 2 MiB or one omitted in a partial review,
  can make a struct appear to have only one declaration.
- A review that loads only one of several platform declarations can misjudge target uniqueness and lose return flow.
- Selector comparison uses the spelling of private names, and inherited private interface requirements can lose their declaring package.
- Methods in `_test.go` can supply or hide promotions in a Go test build that the selector snapshot misses.
- Interface satisfaction can miss a method indexed under a receiver alias.
- Files or directories whose names start with `_` or `.` can supply or hide methods in Prism when the Go tool skips them.
- Generic receivers and instantiated generic embeds can leave methods out of the snapshot.
- An embedded predeclared `error` can cause Prism to miss an implementer because it has no source declaration of `Error() string`.
- A generic type of the repository that implements the interface is not among the targets of a call on an interface; the calls that go through an embedded interface of a method's receiver are left open instead (below).
- An embedded interface with an unread part can prevent use of otherwise readable methods.
- An alias of an inline interface can leave its methods unread.
- A promoted signature or its interface requirement with a nonliteral array length introduced by
  an alias is withheld, even when both signatures use the same alias.
- An array length written as an expression with a decimal point, such as `[1.0 + 31]byte`, does
  not match in a promoted signature.
- A recursive pointer embed can prevent use of an otherwise valid promotion.

Return flow for a call with several targets is tracked in #1172.

A value in `x` of `x.(T).M()` must also have the methods required by the written type of
`x` (`src/resolution/go/asserted_operand.rs`). The operand reader starts from the method
header for fields only when the lexical binding identifies its receiver. It reads a
shadowing binding through the general reader. For the second variable of
`for k, x := range xs`, it reads the element of a written slice, array, or map type on a
field, parameter, or local. Calls, map lookups, and fields of generic receivers may leave
the operand unread.

A defined carrier must select the candidate body and supply the required methods in a
common build. The selector walk respects own methods, fields, and ambiguity at the
same depth. It can prove supply across the caller's builds when every needed declaration
and selector is stable. Direct filtering preserves candidates whose owner can be embedded
by an indexed anonymous, local, or generic struct. These facts preserve potential bodies
without proving the wrapper's complete method set. Signature differences between
same-name methods and forwarding through embedded interfaces remain limits (#1175).

A call `b.f.M(..)` or `b.f1.f2.M(..)` whose `b` is the receiver of the method around it gets its edge from the
declared type of the field (#1088 PR 4b, `src/resolution/go/receiver_base.rs`): `Exact` when every step is
proved. `b` must be the receiver by the declaration at that byte (a shadowing local, a parameter or a loop
variable of the same name is not); the receiver's type a struct of the caller's package, `T` or `*T`; each hop
a field written in that struct itself, its type read in the file that declares it. The last type supplies
either a directly declared method that the caller sees or a named interface whose satisfiers are
found as for a parameter of that type. The interface route requires at least one visible target that
admits the arguments. An empty set keeps the earlier answer and counts `receiver_base_interface`.
The last type can also supply a method promoted from an embedded type (#1257), when the one promotion
decision below, asked with no older answer and every condition of a new certain target, names one
`Exact` target and the type declares no method or field of that name in any build or test file.
As for a parameter of the type, a method indexed under a receiver alias (`type Old = H;
func (Old) M()`) at or above the selected depth prevents a new `Exact` promotion (#1280). If the
alias has no single known target (it is declared once per build, say), a method `M` on it prevents a new
promotion of `M` through any type of its package.
Every declaration used, including the last type and any intervening alias or defined interface,
must be the only one of its name in any build. The declaration must be in a file without a build
constraint or every file of its directory must have been read.

A site with an unproved step keeps its earlier answer and counts the step in
`go_receiver_prereq_drops` (`receiver_base_*`). The rule covers one or two written field hops on the
method receiver; a longer path belongs to the last reader (`element_value.rs`, below). Promoted fields and a method of an interface that the last type embeds (both have a rule below), generic
or indirect receiver types, literal or generic interfaces, parenthesized chains, and assertions on
the field follow the earlier resolution rules. A review reads the directory of each loaded Go file
and of each directory such a file imports; beyond them it can withhold a chain a full load proves. A
file of the package that a review did not load, even one without declarations, also leaves a call on a
collection's element at its earlier answer (known limit): the file could declare another type that
implements the interface, or change what the element is.

A local taken from a field, or copied from another local, has the declared type of that value
(#1257, `src/call_graph/go/field_local.rs`): after `t := s.t`, `u := t` or `t := T{}`, the call
`t.M()` can be answered as `s.t.M()` is. The value of the `:=` or untyped `var` is a name with up
to two written fields, with or without one `&` or `*`, or a literal of a named type. The first name
is bound where it stands (the method's receiver, a parameter or result, or another local read the
same way), with at most 4 declarations in all. Every type name on the way means the same
declaration in every build (`src/resolution/go/settled_owner.rs`). This proof follows aliases only
when each hop stays within the declaring package or the declaring file's import path proves the
target package, including for dot imports. The type is published only when
the call had no `Exact` target and gets one (`src/call_graph/go/receiver_admission.rs`): one method,
declared or promoted, in a file that every build of the caller compiles, which is also the
declaration the proof named, or the targets of a named interface that keep every earlier one. The requirement reader must succeed and every embedded
name at every depth must resolve to at least one interface literal in a fully loaded package.
Every declaration of that name across builds must be a literal the reader used, and those literals
must cover the builds of the file that embeds the name. An interface with no embeds adds no
package-loading requirement. A predeclared type is refused when it is the embedded name (#1315).
An interface with an array length in a signature is refused: methods are compared by spelling (#1299).
Other values, such as an element (it has the rule below), an assertion, a range variable, a package variable or a promoted
field, keep the earlier answer; a method call result is read by the third run of method results
(above), and what follows a result by the last reader (below). So a local copied from a promoted
field keeps it too, although the written call can have a target (below).

A field that a struct has by an embed is typed too (#1180, #1257,
`src/call_graph/go/promoted_field.rs`): after `type Server struct{ *Base }`, the call `s.log.M()`
is `s.Base.log.M()`. The reader runs only where the receiver rules above and the local reader
recovered nothing, and publishes by the same last step as a local. The call is `b.f.M()` or
`b.f.g.M()`. `b` is the method's receiver, a parameter or named result of a function or function
literal, a `var b T`, or a local declared alone from a literal `T{..}` or `&T{..}`. Each name is a
field that its struct writes, or one that exactly one embed of the struct writes itself, one level
down. A lower-case name counts only in a struct of the caller's package. Every struct and type on
the way means the same declaration in every build. An alias of a struct literal can supply its
fields. A name two or more levels down, a base from a call or a copy, or a struct with an unreadable
embed name keeps the earlier answer. An embed with a known name and an unreadable type can stand
beside the embed that supplies the field.

A receiver whose value comes out of a slice, array or map, or is or goes through the result of a
call or a package variable, has the type of the element, result or variable (#1257, `src/call_graph/go/element_value.rs`):
`s.ts[i].M()`, `t.M()` in `for _, t := range s.ts`, after `t := m[k]` or after `t, ok := m[k]`,
`s.ts[i].sub.M()`, `rows[0].M()` after `rows, err := load()`, `load().f.M()`, `s.ts[i].Get().M()`.
This reader is the last one: it runs only where all the others left the call without an `Exact`
target. The receiver is a name or a call with any number of written fields, elements and method
calls after it, and a local is followed to the value that its `:=`, untyped `var` or range clause
gives it, with at most 8 declarations and results together. On the way must be an element, a result, a
package variable, a value that writes its type (next paragraph) or a path of more than two written fields: `a.b.c.d.M()`.
Shorter paths of names and fields alone belong to the readers above. The first name is the method's receiver, a parameter (`...T` is `[]T`), a named
result, a `var` with a type, or a local from a literal or from the built-in `make`. `make([]T, n)`
writes its type; for `make(L)` the reader proves that `make` is the built-in one (no name of the
function, no declaration in any build of the caller's package, which is read completely) and that
`L` is no local name. A result is that of a function of a package, or of a method of the value
before it (declared, promoted, or of an interface): its type is what the signature writes at the
position of the name, a collection too, read in the file of the declaration. For a package function,
the base must be an identifier, with a proved import directory and package clause for `q.F`, or a
known nonlocal lexical binding for bare `F`. Exactly one declaration
of the function is visible to the caller, in a file that every build of the caller compiles, and its
package and that of a named result type are read completely. The reader passes `&` and `*` on the
way. A slice expression has the elements of its operand. Nested collections such as `[][]T` and
`map[K][]T` are read step by step. A field is one that its struct writes, or that exactly one of its
embeds writes. The package of the struct that writes a collection field is read completely. An
element's type is read inside the type that writes the collection, in the file that writes it. It is
a plain or qualified name with or without `*`. Every type name on the way means the same declaration
in every build, and the packages of the collection and of its element are read completely. A
collection may have a name of its own (`type L []*T`, `type A = L`): its elements are those of the
type that its declaration writes, over at most 4 names, and the package of every name on the way is
read completely. Such a type can also be the method's receiver, and `(*l)[i]` and `range *l` read
through a pointer. The last type passes the same admission as a field local, published as
`FieldTyped`: a concrete type gives its one method, an interface its certain implementers, however
many there are. This reader skips elements that a type argument gives and written
pointers to collections (`p *[3]T`). It reads elements of the built-in `make`
through a local, so indexing or ranging directly over `make(...)` is unsupported. It skips results
of other built-in functions, function values, and calls with a parenthesized callee such as `(f)()`. It also skips a result whose type is
parenthesized (`func f() (([]T))`) or supplied by a dot import in the declaring file. Anonymous,
function and channel elements have no name to read.

A value can write its type (`Reader::given_type`, #1257): a conversion `T(x)`, `q.T(x)`, `(*q.T)(x)`, the built-in
`new(T)`, and a literal where the older readers do not take it (`(&T{}).M()`, `T{}.f.M()`, `a, b := 1, T{}`). `make(L)`
has a reader of its own (`Reader::builtin_make`).
The type is `T` or `q.T`, behind `*` or not; a conversion can have it in parentheses. `T` must be bound to no local and `q` to an import, and
`T` must mean one declaration of a type in every build of the caller, so a function, a variable, a local type or a type
parameter of that name refuses. `new` and `make` must be the built-in ones, as above. The package that declares the type is
read completely. An interface at the end of such a path has its implementers, as a parameter of that type has; so has a variable
that keeps a conversion to an interface (`t := Text(x)`). When only a third field or a written type shows the interface, the
answer also has to pass the check of an embedded interface (`go_interface_answer_is_proved`): a generic type that may
implement it withholds the answer, while the shorter paths and the elements of `make(L)` still answer without that type (#1370). Not read: a call on such a conversion itself
(`Text(time.Now()).String()` runs the method of one type, which may stand outside the repository), a type
without a name (`[]*T(xs)`), `new((T))`, a comment
right after the `*` or the `(` of the type (`(* /* c */ T)(x)`), and a field behind an alias (`(*A)(x).f.M()`), as for a declared local.

A type on such a path can be an instance of a generic type of the repository
(`src/call_graph/go/generic_type.rs`): `s.Add(x)` with a parameter or `var` of the type `q.Set[int]`, a
field or an element of that type, inside a method of `*Set[E]`, or after `s := q.New[int]()`,
`s := &q.Set[int]{}`, `s := new(q.Set[int])` and other values of that type. The method is the one that the
generic type declares, for every type argument. Methods are kept under the receiver type as each of
them writes it (`Set[T]`, `Set[K]`), so the lookup goes over all spellings of the one type, by directory,
package clause and name, and the published receiver is the spelling of the method that was found. The
caller must see exactly one such method, in a file that every build of the caller compiles. A local, a
type of the function or a type parameter with the name of the type refuses. An alias of an instance
(`type Ints = Set[int]`) is followed over at most 4 names. A field of an instance is read if its type is
not a type parameter of the struct, behind pointers and as an element too. With a type of another
package on the way, no file of the caller's module may import another module of the repository
(`GoImportIndex::module_is_closed`), as for package variables below; types and functions of the
caller's own package need no import and stay certain. A plain type that an instance or a generic
function gives (`b.log.Run()`) needs that closed module always.

The result of a generic function, or of a method of an instance, is read in the file of its one
declaration if its type is not a type parameter there; inferred type arguments make no difference.
`F[A](x)`, `F[A]()` and `new(Set[A])` are written like an element of a list, and the grammar takes them
for a conversion, an indexed call or a type. So the name must be bound to a function or a type of a
package, no name between the brackets may be a local value, and `new` must be the built-in one: no
local and no declaration of the package in any build has the name.

An older reader takes the type of `b := NewBox(1)` from the name of the function when it cannot read
the result (`ConstructorLocal`). If the function has something generic and its result is proved as above,
that result takes the place of the guess (`CallGraph::go_replaced_guess`). This is the only case in
which another certain target of today gives way; a guess with the right target keeps its record, and
without the proof (a declaration per build, a package read in part, an open module, an interface) the
guess stays.

Not read: a type that a type argument gives (`b.val.Run()`, `func Keep[T any](v T) T`), a call on a type
parameter, a generic interface and results of its methods, a method that is promoted through an
instance or into one, a generic alias (`type G[E any] = Set[E]`), a type assertion (but for the value of
a package variable), a conversion to an instance in
parentheses (`(*Set[int])(s)`), fields of a struct without a name, and an interface, also under another name, behind an instance or
a generic function (`b.reader.Read()` with `b` a `*Box[int]`): the methods of generic types are missing
among the implementers of an interface, so the set could be too small.

The first name of such a path can also be a variable or constant of a package
(`src/call_graph/go/package_variable.rs`): `q.Default.Run()`, `q.Default.f.Run()`, `client.Run()`
after `var client = q.New()`. `q` must be bound to an import, whose package is read by identity and
not by spelling; a bare name must be bound to no local and to no import. The caller sees exactly one
declaration of the name, in a file that every build of the caller compiles, and the package is read
completely, so a variable that another build declares differently is refused. The type is the one
that the declaration writes, or the static type of its value in the file of the declaration: a
literal with or without `&`, `new(T)`, the built-in `make`, a conversion, a type assertion with one
result, a function literal called at once, a call, or a path to another value. A constant of a spec
without a value has the type of the spec that Go repeats. An assignment elsewhere never changes the
type, and a variable of an interface type gives the implementers, not the type of its value. Each
declaration counts among the 8 of the path, which also ends a cycle. Not read: variables of an
anonymous struct, of a generic type or call beyond what is said above, of a type outside the
repository, a value received from a channel, and an operation (`a + b`). A variable that holds a function (`q.Hook()`) is no receiver. A bare name beside a dot import stays open. "Every build" means the builds of the directory: a file list given to `go build` or `go run` by hand can combine files that no such build combines. No file of the caller's module may import another module of the repository
(`GoDirFacts::module_leads_out`): Go may take another copy of that one than the directory with its path (`replace`, `vendor`, a workspace), and an alias, an embed, a field or a result on the way could come from it. This holds for the declarations on the way and for a concrete type. A variable of an interface type gets the implementers of the whole repository, as a parameter of that type does, also one in a copy of a module that Go does not take. "The caller's module" is that of an ordinary build; `-modfile` and `GO111MODULE=off` are not modelled.

A Go call `p.M()` on the method's own receiver looks `p`'s type up by identity: directory, package
clause and name (`src/resolution/go/own_receiver.rs`, #1257). The site facts must prove
that `p` is the receiver and the identity must list the enclosing method; otherwise the lookup by bare
name stays. A receiver with type arguments (`P[T]`) finds the one method that `P` declares under any
spelling (`P[K]`) if every build of the caller compiles it; else its lookup by the spelling stays.
Build tags are read as Go sets them: an operating system or architecture given by hand (`-tags nacl`) is
not modelled.
Declarations in files that Go
ignores by name count only for a caller in such a file, those in a `_test.go` file only for a test
caller. One declaration of `M` on the identity is `Exact`; if the lookup by name also finds another
target, the caller's build constraint must imply the declaration's, else it is `NameOnly`.
Several declarations, one per build, are all `NameOnly` targets. With no declaration, the method
is promoted or unknown. Beside a namesake, if the view names no visible method, candidates of the
caller's package stay `NameOnly`. A shallower embedded type the view cannot use, in either package,
can hide such a candidate, or the candidate can be promoted only by a namesake. A visible method
named by the view rules out a different candidate in this case. A call with no target drops
`UnknownName`.

A Go method promoted from an embedded type has one decision, for a receiver with a written type, an
embedded field read as a receiver (`s.Base.M()`) and a method's own receiver
(`src/resolution/go/promoted_route.rs`, #1257). The promotion snapshot's method view names the
method by the identity of the receiver's type; the older lookup by bare name only says what the
answer was before. A unique function the view names is `Exact` `EmbeddedPromotion`. For a
compiling selector, uncertainty about an embed's method set can hide a winner only from a
smaller depth. At the same depth a second supplier would make the call ambiguous. Recursive
paths stop when they revisit an owner. The call view compares build variants by selector, so
unrelated build-tagged methods do not weaken a stable target. Alternative bodies for the
requested method remain `NameOnly`.

If the package declarations of an unqualified embedded name leave a gap in the embedding
file's builds, a predeclared name or a dot import in that file can supply a different type.
Its method set is unread at the embed's depth (#1216).

A function that was not the certain answer before also needs files on the way (the type,
each struct passed and the method) that cover the caller's build, with a `_test.go` file among
them only for a `_test.go` caller. Their packages and the packages of types embedded above
the method must be read whole. For a caller in a `_test.go` file, a test-file declaration
of that selector on the way preserves the earlier candidates and their grades. An existing
`Exact` edge to the uniquely identified declaration can stand when its signature cannot be
canonicalized. An embedded interface winner (without the proof below) or an unproved selector keeps older candidates
as `NameOnly`. An unexported name is decided only for a method of the caller's own package.
The interface manifest shares the field-proof decision and the typed promotion decision.

The certain targets of a Go interface call are repository bodies with a proved path in a
modeled build that contains the caller. An implementer whose selected method comes from an
embedded repository interface forwards to the bodies of that interface's implementers
(#1378). The caller, each carrier and its selected field path, the final receiver declaration
and the body must coexist in one build. Build exclusions that decide a selector stay with the
path. The packages of that build can include at most one command and one package clause per
directory. The command can include at most one file declaring a package-level `main` function.
A test caller can also use its directory's package together with its external test
package. Array lengths must agree by identity in every required method along a forwarded path.
At a direct assertion, the asserted and operand interfaces constrain the outer carrier,
and arity constrains the body. For a local assertion the manifest lists the resolver's bodies.
Local assertion forwarding is pending. The proof says which bodies can run for a value of the
type and does not track whether the program constructs such a value at the call.

Missing files, unread selectors, and paths that exceed the build proof budget keep the base
answer. `go_interface_forwarding_withheld` in `nav call-stats` counts undecidable build
checks and refusals when the search cannot establish the declarations or method supply
needed to join a forwarding path. It also counts supplier partition budget failures for
direct-only owners. Package-coexistence refusals do not increment it. Selector, array-length,
and call-site assertion checks can also refuse an edge without incrementing it. Library
bodies and carriers whose method sets the graph cannot read (including anonymous, local,
and generic carriers) are outside this search. A declared method on an unread receiver
can still be a base target of a direct interface call.

A call `x.M()` on a struct that has `M` from an embedded interface `I` runs `x.I.M()`. On the method's
own receiver, and on one or two written fields of it, it has the targets of a call through a named
field of the type `I` (`src/resolution/go/embedded_interface.rs`, #1257), also where the named field
itself is not answered: behind a local type spelled like `I`, or as a third written field. For a field the receiver of the
site is published as `I`, so the resolver, the manifest and the registrations of method values read
one answer. It is given when

- the method view of the promotion snapshot selects `I` for `M`, and one shortest way of fields leads to
  `I`: a method, a field or an embed of the name above or beside it, a second way to the same
  interface, and an unread embed at its depth or above refuse;
- the struct, each struct on the way and `I` are declared once in any build and cover the builds of the
  caller, and no `_test.go` file adds an `M` on the way;
- the caller, every written receiver type (`x`, `H` and `F` in `x.H.F.M()`), the embed
  path and the interfaces that declare the requirements belong to one module. An embed names
  its type by a bare name or a resolved import. A target can be in another module if its import
  path names exactly one repository directory. A vendored copy is not looked at, as everywhere for Go.
- no receiver alias writes a required name, and no possible implementer has a body the answer
  lacks. The same walk reads embeds in local and anonymous structs with two or more embeds,
  and in structs defined by generic instances. A type of a function body over a type of the package
  (`type plain Config`) has its fields and what they promote, but not its methods. If a part of a
  local type over another type, or of a local or anonymous struct with two or more embeds, is not read,
  whatever the reason, it can hold every body of the repository that fits, and the call stays open,
  unless the caller's build does not read the file (`_x.go`, a test file). This is on the open side: a
  field that hides the method, or a base without methods in an unusual spelling, is not looked for.
  A local type over an interface keeps the methods of the interface. A local struct with one embed has
  the answer of that embed. For `struct{ io.Reader; Other }` the call can name repository bodies
  proved through a repository interface. Bodies behind `io.Reader` or another external embed
  remain outside the search. Build tags are not compared here, and a `p_test` file is not taken to see the
  test files of `p`. For a type of the package only the bodies that were found count:
  one over a base that is not read (`type Wrapped Boxed` over an alias of an instance) can hide a body,
  as for the named field. The strict rule for those too would lose 133 of 238 answers in the corpora.
  Private method names are kept by package.
- an unread embed may supply a missing method. An outside embed or a type defined over an outside
  generic instance may supply exported methods whose signatures name no repository types.
  A same-origin dependency may also name repository types or forward a private method by
  embedding a type of another repository package. The origin is the first path segment, with
  the account or organization segment included on shared hosts such as `github.com`.
  A dependency from another origin that imports this repository remains a known limit.
  So does a dependency of the same origin that embeds a repository type whose body the answer lacks
  in a type of its own: leaving every such call open would lose 70 of 238 answers in the corpora.
- the call had no certain target. A possible target goes only if its type and the types that embed
  it cannot implement the interface. An own method hides deeper bodies when its declarations
  cover every build of the type. Under that coverage a different own signature excludes the
  type. Arity, constructors and type identities compare at each position, so an unread name or
  nondecimal array length leaves only its own comparison unknown.

Parameters, locals, elements, results and longer chains keep their earlier answer. The named
field itself has gaps in method-set discovery (#1370). An implementer declared only in a
`_test.go` file can be missing, and a method with a body for each build gives all of them.

Known limits of the promotion:

- Prism answers for the build of the caller's file. A call in ordinary source keeps that
  answer when reached in the package's test build, even if a test file installs a nearer method.
- The result-receiver rules still apply to `makeS().M()` in a test file. The method-result
  route can miss a nearer method declared in that test build.
- An embedded interface deeper than a concrete method can still divert a written receiver
  through interface dispatch (#1280).
- A missing file can hide a shallower declaration on an otherwise known type. Prism can
  preserve the older certain answer in this case.
- An embedded type that is a struct or an interface in one build and a type of another kind in another
  (`syscall.WaitStatus`) can hide a method behind it. The methods of that other kind are known when it
  is written out (`type Hook func()`); an alias or a type defined by a named one is a doubt for every
  method behind it, which then gets no certain target.
- A correct target can stay `NameOnly` when the receiver or method exists in only one build and the caller is in that build, or when a declaration of the same name is in another package's `_test.go` file or a build that excludes the caller.

A Go bare call `f(..)` binds a function of the caller's own package or nothing (#1088 PR 0x, `src/resolution/go/bare_call.rs`). When the same-file rung (R4) and the same-package rung (R4.5: same directory without the files Go ignores, `_x.go` and `.x.go` (the same-package rung skips files Go ignores by name unless the caller's file is also ignored; the repository-wide rung can still return an ignored declaration when a dot import may supply the name), then package clause, build constraints and `_test.go` visibility, so a `_test.go` declaration only for a `_test.go` caller) find no function of that name while another package declares one, the site drops `UnknownName` when resolution reaches R5 (an earlier exit stands: a same-directory pool whose every candidate is filtered, such as a `_test.go` declaration seen by a non-test caller, drops `GoSamePkgAllFiltered` and is not counted), counted `go_bare_call_outside_package_drop` in `nav call-stats`, and never reaches the repository-wide rung R5 (`free_single`/`free_multi`). R5 had bound calls of the builtin `new`, of a local function value and of a parameter to a same-named function of another directory (on the six Go corpora 40 Exact edges, every one a call of a function value by the go/types oracle, and 2 NameOnly sites; no correct edge lost). Go never puts another package's declarations in scope under their bare name, except through a dot import: in a file with a dot import (`import . "p"`), an exported name (first letter upper case) may come from the imported package, so such a site keeps the earlier route, R5 included. The drop of an exported name also needs proof that the graph collected the caller file's dot-import facts (`go_dot_import_facts_files`, set by the full and incremental builds); a lightweight graph (`build_skeleton`, `build_direct_subset`, after `remove_files` or `merge`) has none, so an exported name keeps the earlier route there. An unexported name never comes from a dot import, and a dot import is file-scoped (a sibling file's gives nothing). A site whose only same-named functions are in other languages keeps the earlier route, where the family filter drops it (not counted). Other languages keep R5.

A written Go call `f(..)` whose `f` is a local (a parameter, a variable, a named receiver, a local type) never names the function `f` of the
caller's package that the local hides: it drops `UnknownName` before R4 (`src/resolution/go/local_name.rs`, CPG v290). Asked only for the
record that the source writes: the record of an indirect call has the same span and names the value, so it stays where there is one. The rule itself does not look up
the value: a certain target needs a proof that the value is that function, and the same name is none (a receiver `func (f Fn) Run() { f() }`
holds whatever was converted to `Fn`; `f := f` is not followed either). Known limits, pinned in `tests/lang/go/local_callee_test.rs`: a file
without certified boundaries keeps the wrong function, and `f := g; f()` has no target, since the scan for aliases skips a name that a
function has.

A call belongs to the declared function around it. In the value of a package-level `var` there is none, so two parts of such a value are
callers themselves (`src/ast/go/package_values.rs`, `src/anon_owner.rs`). The outermost function literal (`var cmd = &C{Run: func() { .. }}`,
CPG v296) is named `<anon@line:column>` as an anonymous JS/TS callable is, and the calls of the literals inside it are its own. A call
outside every literal (`var client = dial(addr)`, `var _ = Describe(..)`, CPG v299) belongs to the value, which is named after its variables:
`var client`, `var a, err`, `var _`; each line of a group is a caller of its own. A value without such a call is no caller, and a constant or a type
(`[len("a")]int`) runs nothing. Both kinds are resolved by the rules of a declared Go function and need no JS/TS binding certificate
(`needs_binding_certificate`). They are callers only: they are not in the function table (`nav functions`, the parent function of a
diff line), a symbol seed cannot name them, and they have no data flow and no control flow. Package values are also excluded from callable lookups by line,
including lookups that can return anonymous function literals. The public navigation JSON represents a package value with the existing `SymbolRef::Function`
variant and its `var …` name for wire compatibility. Text and MCP display labels use the owner name alone. A value can check nothing, so `membrane` and `echo` make no finding that blames it for a call
without a check. Known limits, pinned in `tests/lang/go/package_literal_test.rs`
and `package_value_test.rs`: a local that holds a function (`run := serve; run()`)
is not followed inside a literal, a function that a value or a literal in it hands on (`D{Run: a}`, `pick(a)`) is no target of the call
that runs it, and of two `var _ = ..` on one line only the first is a caller.

A Go function handed on as a value has a registration record (`src/call_graph/go/registrations.rs`,
`src/ast/go/registration.rs`). `nav callers` says "registered by var cmd @ line 33, field RunE"
(`callback_registration`, always NameOnly). The places are a value in a literal (`C{Run: f}`,
`[]C{{Run: f}}`, `map[string]F{"a": f}`, `[]F{f}`), an argument or conversion (`use(f)`), an
assignment (`c.Run = f`, `g = f`, `table[k] = f`, `g := f`), `return f`, and the whole value of a
package-level `var`. A blank assignment target or a blank name in a local `var` declaration
does not register its value. Go's lexical scope decides whether a local hides the package
function `f` or the import in `pkg.F`. A declaration in a compatible file of the same package
rules out an unnamed import for that name, and if the name could still be an import, a function
handed on by a selector assignment keeps its row without a field label. When lexical scopes are
unreadable, bare function names in supported forms can still use the older local-shadow check.
The registrar is the declared function
around the place or, in a package-level value, the outermost literal or the value (`var cmd`, #1326,
CPG v301). A value that only registers has no function node or call edge.

A method is handed on in the same places (`src/call_graph/go/method_values.rs`, CPG v304):
`use(c.serve)`, `h.inner.serve`, and the method expressions `(*T).serve` and `T.serve`. The scan
looks for selectors with a known method name and skips bare operands that may be imports or
have unreadable bindings. The receiver pass resolves each candidate as `c.serve()` in its
place and requires a recovered type or a binding to the enclosing method's receiver. Type
recovery includes the call reader's constructor-name heuristic. For an interface, the pass
records the targets that the call reader finds under the constraints it can recover. Direct
assertions and locals initialized by assertions can supply an additional operand constraint.
The pass skips name-only lookup rungs (`r6_*`) and targets identified as functions held in
fields or locals. Written types in method expressions, composite literals and conversions
(`T.serve`, `(*T).serve`, `T{}.serve`, `T(x).serve`, `(*T)(nil).serve`, and their qualified
forms) require a binding to a type declared in a compatible build. The receiver query is kept
out of the call records, and method rows have no field key.

A struct literal can name the field in the row. A local type name or a known map or list leaves
it unnamed. For an external or unread qualified type, the key must be exported and cannot name
a local or a package-level constant or variable. Only a keyed literal with a written type and
bare identifiers for the key and value (`C{Run: f}`), or a single assignment `c.Run = f`, can
carry a field key. A parenthesized target such as `(c.Run) = f` can display the field name.
A field key requires a declared function and a proved function field. A literal such
as `C{Run: (f)}` or an assignment to a field that is not proved to hold a function (`h.on = f` on
the method's own receiver) still gives a row. Only a field key lets a call through the field name
the function. A local `var f = C{Run: f}` can register the package function `f` for `c.Run()`,
while a locally declared `C` hides the package struct from the literal.
A row without a field key is omitted if a compatible build can bind the value name to a variable.

Known limits include instantiated function values (`f[int]`), declarations with multiple build
variants, and receiver types the call reader cannot recover. Examples include parenthesized
field chains, local types, type parameters, package variables
without a written type, and qualified package variables and factory results. When one selector
is a method expression in one build and a bound method value in another, the expression's
row can be the only one shown.

Comments or spaces inside an assertion selector and a `var` that widens the asserted interface
can lose the additional operand constraint. Two methods with the same name on one line share
a method identity (#1331 point 5). Names introduced by a dot import have no registration row.
A file with unreadable scopes gives no row based on a written type.

## Go Import Specs & Site-Local Binding

Go import specs and site-local binding (#1088, `src/ast/go/import_specs.rs`, `src/ast/go/qualifier_scope.rs`; read by the import-identity facts) assume source the Go compiler accepts: a file Tree-sitter parses without an error that Go rejects can still get an import answer from `binding_at` (a pinned known limit). `binding_at` answers `Unknown` for every query of a file that is not boundary-agreed (`src/ast/go/boundary_cert.rs`; a file whose tree holds any parse error is never agreed, since error recovery can hide a missed separator and the clean declarations beside the damaged one are refused too; the verdict is computed once per `ParsedFile`): at some semicolon Go inserts at a line break (after an identifier, a literal, `)`, `]`, `}`, `break`, `continue`, `fallthrough`, `return`, `++` or `--`, at a newline, a line comment or a general comment holding a newline), Tree-sitter ends no statement, spec, declaration, field or interface element.

## Dispatch Tables (C and C++)

Level 2 adds targets from certified C array initializers (#1174). C++ gets no targets from
this rule. The index accounts for uses of the table name across the parsed file and keys
calls by their byte spans.

- A one-dimensional file-scope array needs exactly one braced initializer. File-scope
  declarations of the same array without an initializer may accompany it. The declaration,
  initializer and containing function must parse cleanly. Preprocessor nodes around the
  declaration or inside the initializer disqualify the table.
- Other uses of the table name must be subscript reads, uses in `sizeof`, or a sole argument
  to a count-like call. A local declaration, macro use of the spelling, write or address taken
  disqualifies the table. An `asm` output writes its operand. Access through a proved pointer
  field reads that field. A count-like call must have a bare callee with no same-file declaration
  and no known repository function. A same-file counting macro must contain `sizeof` and be
  free of `=`, `++`, `--`, `&`, `{`, `;` and calls other than `sizeof`. For the check on
  counting macros, `(name)(` is treated as a call unless the name is a C type word or ends
  in `_t`. A subscript read passed to a same-file function-like macro requires a body free of
  assignments, `++`, `--`, `&` and calls other than `sizeof`. Comparisons and `&&` are read tokens.
  An object-like macro whose body is a single macro name inherits that macro's read check.
  Cycles and conflicting alias definitions disqualify the table. Comments and literals are ignored
  when checking replacement tokens.
- Array slots are all positional or all distinct `[X] =` designators. A decimal integer
  spelling or a plain identifier can be used, and plain ASCII character literals can be used
  in tables that use character designators throughout. For rows, a struct defined once in
  the file must establish the field layout. Same-file typedef chains can identify row and
  field types. A same-file macro matching the row tag, a typedef used by the layout or any field
  name disqualifies the table. Each row uses positional entries or unique `.field =` designators.
  A designator can name a field of unknown type and supplies its value directly. Positional entries
  require a known field type. Standard scalar typedef spellings such as `size_t`, `uint32_t`
  and `bool` count as scalar when the file has no definition for them. Aggregate fields consume
  one braced entry, and a string literal consumes one one-dimensional array of `char`, `signed char`
  or `unsigned char`. A row containing only a positional integer zero or `NULL` contributes no targets.
- Calls select `t[i]` or `t[i].field`, with optional parentheses and dereference around
  the callee. Each selected slot across the initializer contributes a known function name
  or its address, optionally parenthesized or cast. A scalar row field can wrap its initializer
  in a single pair of braces. A nonfunction declarator of the same name anywhere in the file
  disqualifies the table when that name initializes a selected slot. Empty slots, integer zero
  (including spellings such as `0L`, `0UL` and `0x0`), and `NULL` contribute no target. Any other
  selected initializer that cannot be resolved to a known function disqualifies the table.
  A certified site uses the certificate as its sole source of indirect targets. Level 4's
  field-name fallback also skips other calls in the same caller on a line with a Level 1 or
  Level 2 target.

Symbolic designators are compared by spelling, so `[CMD_A]` and `[CMD_ALIAS]` may denote the
same slot. The certificate trusts a callee absent from the file's macro definitions for a
subscript argument and trusts an otherwise eligible count-like call without a same-file macro.
It does not track macros that forward an argument as an lvalue, as in `SLOT(t[0]) = h2`.
Whole-array typedefs, nested subscripts and mutations outside the file are beyond this proof.
The certificate compares names as spelled, so line splices within names, `\u` escapes,
`##`, header macros and linker names are outside its model, and it names both definitions
of a function under `#if` as it would for a direct call.

## C++ template functions (#529)

A template function is one function: the `function_definition` inside its own headers.
The definition supplies its identity, displayed span, CFG entry and data flow. Review and
navigation assign header lines to that function, and the call inventory includes header
calls once. Class, variable and alias templates have no function entry. A template
parameter (`template <int N>`) is outside the function's parameter list.
Line lookup considers header extents even when same-name definitions share a start line.

A C or C++ call to a template definition in another file keeps that target as possible.
A `.h` file still uses the C grammar and its local function inventory. The candidate
count and confidence of calls from it can change when the target is a C++ template.

## C++ operators and destructors outside of their class (#529)

`operator==`, `S::operator()` and `S::~S` have a name and an owner (`languages/cpp.rs`), so calls in
their bodies are recorded. A destructor outside of its class is `~S`; one in the class body keeps
the name `S`. A definition with several qualifiers (`a::b::f`, `L<K>::I::next`,
`a::S::operator==`) and a conversion operator stay without a name; a literal operator (`operator""_n`) has its suffix as its name.
Only calls that stand in the body are recorded: what the signature names (`decltype(f())`,
`noexcept(f())`, a default argument) is not called by the function, and a method of a class in the
body is a function of its own (`in_cpp_body` in `ast/call_membership.rs`).

A call in such a body is answered as in an ordinary method, or with less certainty: a certain target
becomes a possible one if another declaration of its name is seen that the call can mean
(`cpp_overloads/rivals.rs`). `ast/cpp_places.rs` reads every place of the name in the C and C++
files; a form that is no known use counts as a declaration. Not seen, here as in every C++ body
(#1374): a declaration that a macro makes, an alias of the class before `::`, an aggregate of the
name, argument-dependent lookup behind a method, constraints, files that prism does not read.

- A declaration with the same scopes, written parameter types, qualifiers and template status is the
  target itself. If one of the two files has parse errors, one scope may be a shortened form of the other;
  so the method of `X` stays certain in `B::X` there, as in an ordinary method.
- The number of arguments excludes a declaration only if it takes fewer; a default can stand
  elsewhere.
- A local variable, parameter or lambda counts only for a bare call, and only in the block, loop or
  function that it reaches; in a function with parse errors, in all of it.
- For a bare or member call: if the target is a method of the class around the call, only that
  class counts. Owners are known by their last name, so a method of `A::X` is not certain in `B::X`.
- For `N::f(..)`: a method counts only if its scope is named `N`.
- A bare call outside of any class cannot mean a method.
- A macro that changes the name, or a target whose declaration is not found, is a rival.

With a rival all targets are possible, and the rivals with a body are added.
Visibility is not proved: a method of an unrelated class, or a function of another file, can be among
them. An explicit call `p->~S()` or `a.operator+(b)` has no target, as before: the name alone does not
say of which class it is. (`value.operator+(b)` beside a function `value` is still taken for a call of that one, #1374.)

## `.h` files that are C++ (#529)

`Language::detect(path, text)` (`languages/header.rs`) decides for a `.h` file by its text, for all
others it is `from_path`. The loaders, the old versions in `contract` and `delta`, and the checks of
the executable owner use it; everything behind them reads `ParsedFile.language`.

- **C++** is a namespace definition, a class definition, a template head, or a struct or union with
  a function body in it. Tokens are read, so comments, literals, directives and attributes say
  nothing. `using`, access labels and `::` alone say nothing either.
- **Text for a C++ compiler only** says nothing. The detector recognizes `__cplusplus`, `__GNUG__`,
  `__cpp_*`, `__has_feature(cxx_…)` and `__has_extension(cxx_…)`, including aliases defined in the
  header. It skips arms from the first condition that uses one of these tests. `%:` can open a directive.
- **Undecided, or text that does not add up, is C.** Argument counting can retry a damaged header
  read as C with the C++ grammar. Headers read as C++ use their original argument lists.

The graph resolves without the files, so it stores these headers (`resolution/cpp_headers.rs`).

- **Bare calls** are answered as in a `.cc` file, or with less certainty: a certain free function
  becomes a possible target if a rival is seen (section above, with its gaps), when such a header
  holds the call or a function of the name.
  A `friend` with a body in the class counts as a free function here.
- **C callers** see unqualified free functions of such a header, excluding function templates,
  specializations and operators, if the C grammar inventories a definition with the same start line and
  name span: at file scope, in a namespace, and for recovered definitions. Both grammars must agree whether it is
  `static`. So C sees no definition that it did not see when the header was read as C. For these callers the
  `static` names of the header and the count of `int f(int template) {` are those of the C grammar, and a macro of
  the including file leaves the count open. For a call from C++ that count proves nothing for a target, only
  against it. This limits the candidates; it does not
  prove that every answer is that of a header read as C: a method and a function of one name on one line share one
  identity, and C loses the function. A written `extern "C"` alone does not count (the definition can be in
  a dead branch, renamed, internal or weak); a definition with C linkage that only the C++ grammar reads
  (`extern "C" auto f(int x) -> int {`) stays a gap. The filter runs before direct and callback lookup.
- **Languages outside C and C++** exclude these headers before candidate lookup. `.cc` files
  participate under the existing rules (#840).
- **Nested classes of one name** (`A::Iterator`, `B::Iterator`): the graph knows a method by the last
  name of its class, so a bare call in the one has the methods of both as possible targets, as in a
  `.cc` file.

## Bare C++ calls of a method in the same file (#529)

`m(..)` in a method body or a `TEST_F(F, N)` body can resolve to a method defined directly
in its class or fixture. `member_calls.rs` uses `cpp_classes.rs` to prove the target before
overload filtering. A failed proof keeps the ladder's answer.

- The call is in the nearest function body. Signatures and initializers outside that body
  keep the ladder's answer. A local class's fields cannot borrow the outer function's proof.
- The class and method are unconditional, with the guard exception for `.h`, `.hh`, `.hpp` and
  `.hxx`. The class name is unique in the file and is not a macro. Templates can defer binding,
  including methods with `auto` or `Concept auto` parameters.
- The fixture directly derives from `testing::Test` or `::testing::Test` and precedes the test in
  the same namespace, including unnamed components. No namespace component is a macro. A
  top-level `gtest.h` or `gmock.h` include precedes the test. A definition of `TEST`, `TEST_F`
  or `TEST_P` anywhere outside a trusted header defeats fixture certainty across the repository.
  A reachable, detected undefinition of `TEST_F` outside `gtest/gtest.h` also defeats it.
- No nearer declaration or include can change lookup. The fixture name, `TestBody` and
  `F_N_Test` are reserved. Every name in a `using` declaration counts.
- The statement consists of the written tokens after the last `;`, `{` or `}` outside every
  parenthesis, through the end of the outermost parenthesis group around the call, or through the
  end of the call when there is no such group. Comments are ignored and an unclosed group runs
  to the end of the file. If a conditional directive starts after the first token, a delimiter
  in one of its arms cannot establish a new statement boundary for another arm. Every arm begins
  with the groups that were open before the `#if`, and the text behind `#endif` stands in the
  deepest group that an arm leaves.
- A directive after the statement's first token defeats the proof. A directive before the
  first token is outside the statement. Every identifier in the statement, including the call
  and its arguments, must be free of repository macro definitions. A `#define` anywhere in the
  repository counts regardless of includes, but for the public names of GoogleTest (`EXPECT_*`,
  `ASSERT_*`, `TEST*`, `TYPED_TEST*`, `FAIL`, `SUCCEED`, `ADD_FAILURE`, `ADD_FAILURE_AT`,
  `SCOPED_TRACE`) in a trusted header: a `.h` file whose name starts with `gtest` or `gmock` in or
  below a directory named `gtest` or `gmock`.
- Some macros of GoogleTest do more with an argument than evaluate it in the test, so they always
  count: `EXPECT_CALL` and `ON_CALL` rename the call, `EXPECT_DEBUG_DEATH` and `ASSERT_DEBUG_DEATH`
  lose the pattern in a release build, `EXPECT_FATAL_FAILURE` and
  `EXPECT_FATAL_FAILURE_ON_ALL_THREADS` run the statement in a class of their own, and `GTEST_*`
  and `GMOCK_*` are internal. Every other public macro with arguments that are expressions keeps
  them, with and without `NDEBUG`, exceptions and death tests (all 149 macros of one copy expanded).
- The exception is a forwarding macro directly before the opening parenthesis of a group around
  the call, with the call in a forwarded slot. Every definition must be a readable nonvariadic
  function macro with no `#`, `##`, repository macro, brace, or keyword `class`, `struct`,
  `union`, `namespace`, `using` or `typedef` in its replacement. The corresponding parameter
  must occur as a whole argument on every use, at least once, within groups led by plain or
  qualified names independent of the parameters.
- The proved argument count fits exactly one method. A method without a body can get defaults
  elsewhere.

Inherited methods, out-of-class bodies, constructors, `this->m()` and `TEST_P` use the existing
steps. `Exact` certifies static binding even when dispatch can reach an override.

A macro defined only on the command line, outside the repository or in a file the census does
not read is unseen.
A macro replacement that declares a name is outside the declaration scan.
`#import` and spliced lines are outside the body and declaration checks.
A GoogleTest copy with changed helper macros can produce a different test body.
A fixture in a header can be hidden if its guard is defined elsewhere.
A macro-spelled test name can expand to a different generated class name.

## A macro before the name of a C++ class (#529)

`struct LEVELDB_EXPORT Options {` is a function without a parameter list to the grammar. The parser
gets the text with the macro blanked, byte for byte (`src/ast/cpp_class_macros.rs`), and
`ParsedFile::source` keeps it. The tree then has the class with its members, bases and constructors.

- The shape is read from the text: `class`, `struct` or `union`, one or more words without small
  letters, the name, `final`, the bases, `{`. A function has `(` after its name.
- The body has to declare a constructor or destructor of that name, and `;` ends the declaration.
  An object `struct SQL query{..};` and a function have no such member, and neither has
  `struct URL FINAL {`, whose macro stands behind the name.
- `= default` and `= delete` are no evidence. A class with nothing else stays as it is: its
  constructor has no body anywhere, and `X()` finds the entry of the class.
- The class is then like the same one without the macro. That also holds for what prism does not
  read in a class, such as the call in `int size = init();`.
- In a file that is read as C, and that includes every `.h` file, `class X {` is a function with or
  without a macro, so only `struct` and `union` are read there.

## Overloads of C++ and the number of arguments in C (#1331)

A name binds a call to a function, and a C++ name can have several. `src/resolution/cpp_overloads.rs`
checks certain targets of source calls against their number of arguments.
`recompute_indirect_calls` builds the index before resolving indirect calls.
`weigh_cpp_overloads` applies it before the final occurrence check in `admit_and_filter_family`.

- A single certain C++ definition stays certain unless it is proved to reject the count. With
  several, one must be proved to take the count and every other must be proved to reject it.
  Otherwise all remain possible.
- C policy applies to every `.h` caller (#529). A proved mismatch makes all certain targets
  possible. Several certain targets can stay certain when they all fit.

The syntax trees supply argument and parameter counts. C++ syntax can recover a `.h` call or
parameter list that the C tree could not read. In either tree, a comma between angle tokens
leaves the count unknown unless all three are within the same parenthesis, bracket, or brace
group inside the list. Constructor member initializers and explicit destructor calls have no
proved call count. A destructor cannot be a regular call target. Unrecovered parse errors,
directives, explicit object parameters, packs, and definitions sharing a line identity leave the
count unknown. A lone unnamed type that may denote `void` leaves a zero-argument fit unknown.
A list with one parameter and an empty macro has no proved count.

A definition outside a `.c` file can prove that a call supplies too many arguments. A shortage
below its written required parameters is unknown because another declaration can supply defaults.
A `.c` definition can also prove a shortage. A C-style ellipsis keeps the lower bound.

Arity macro scopes follow literal includes through parsed files and the loader's text-only files.
An ordinary quoted include prefers the file beside the includer. Other relative targets
match path suffixes. `#include_next` searches all suffix matches except the including file.
An absolute include matches in either suffix direction. When no path matches, as behind a
directory link, every file of that name counts. A header under analysis or a computed
include uses repository-wide macro evidence. A bare operand with no repository definition is
treated as external. Include conditions are ignored. A lost census input makes macro evidence
incomplete.

Known limits include macros from the compiler command line or outside the repository, and
macros that change a header definition's name. A computed include spelled inside a string can
widen the macro scope. Other limits include a called name hidden by a member, `getchar()` bound
to a method of the same name and count, and alternatives of an `#if` in C.

## Static-Binding `Exact` Contract, JS/TS Aliases, `require` & Module Routes

`Exact` is a static-binding grade: the site's name resolves, by the language's declaration, scope, import
and export syntax as prism models it, to exactly one callable. It does not assert runtime truth. Runtime
mutation of module objects (monkey-patching, reflective writes, `eval`, host globals, re-acquisition through
`require`/`import()`), from the same file or another, is out of model for every rung and every language
(replan probes, 2026-09-25). Producer-side mutation is modeled only where mutation is the construction
idiom (CJS `module.exports`, `src/ast/js_cjs_export_barriers.rs`). A slice that wants to model runtime
mutation proposes it as a new contract, not as a precision fix to an existing rung.
JS-family property-write guards assume an intrinsic is intact unless the analyzed file rebinds, assigns, deletes or shadows its name or a global-object alias of it, with replacement through input data, another script or an accessor outside the proof model.
For Go, Exact does not depend on the workspace, on `replace` lines, on vendor mode or on the directory `go` is started in, and prism chooses no build configuration: only the caller's own constraints narrow the declarations of an imported function, and the build alternatives left are `NameOnly` (#1088 PR 1g).
Rust Exact does not depend on build configuration: a site is Exact only if, in every configuration in
which the site itself compiles, it binds the same callable; conditions implied by the caller's own `#[cfg]`
context are assumed true. Rungs do not evaluate `#[cfg]`/`#[cfg_attr]`: every cfg-gated item is a candidate,
and cfg alternatives that meet in one pool demote or refuse. A cfg-gated target whose competitor the rung
cannot see stays a documented gap (#527 measured 0 cfg-caused wrong Exacts in 57 adjudicated tokio sites;
fencing failed its cost bound). Tier-A's rust-analyzer oracle uses default features and the host target.
Known JS/TS, React and Node resolution gaps, with options and tracking issues, are listed in
`docs/features/language-coverage/js-ts-known-gaps.md`; update it when a slice closes or finds one.

A JS/TS local alias is followed when a bounded chain
of unique, unwritten `const` bindings reaches one callable, an import, or a namespace-import
member proven per export (a source-backed span, a relative module); that route is binding
evidence, spelling alone is not. An alias that is not followed, or whose terminal is not proven,
keeps the earlier resolution. A JS/TS `const x = H(...)`, `const { k } = H(...)` or `const [a, x] = H(...)`
(`H` a bare identifier proven to be exactly one in-repo function, by the same routes) is followed one
returned-value step: when every value-returning statement of `H` selects the same callable from an object
or array literal (spread-after-key, computed key, accessor, duplicate key, async/generator, a parameter or a
call result all refuse), the site binds that callable as seen from `H`'s file; a site the fact does not
prove (not exactly one Exact target) has exactly the earlier records, and no edge is removed.

A JS/TS call through a top-level relative `require` binds Exact (kind `import_member`, a followed binding) when it names a
callable the producer's CommonJS exports prove: `m(..)` for `const|let|var m = require('./x')` with `module.exports = f`
(`f` a declared function, or a `const|let|var` arrow or function expression), `m.f(..)` and `require('./x').f(..)` for
`module.exports = { f }`, `{ f: g }`, `module.exports.f = f`, `exports.f = f` (or a function expression member, named `g` with any `f`: #627), `module.exports = function g() {}` and `{ f: function g() {} }` (a named function expression written in place; the target is the indexed callable with the expression's own bytes, never a same-spelled declaration; anonymous, arrow, parenthesized and generator values, a duplicate or mutated export object, and any producer with an ESM export refuse these forms; ESM importers of a CJS producer gain these facts too, as they have for declared exports),
and `f(..)` for `const|let|var f = require('./x').f`. The proof is `JsExportFacts::cjs_callables`/`cjs_module_callable`
(`src/ast/js_cjs_terminal.rs`), recorded only behind the export-object barrier and the terminal proof, in a file with no
ESM export (a file with a program-level `export`, TS `export =` included, is an ES module: its `exports`/`module` writes are no export claim for any consumer form, require, destructured, `.f`, ESM import or namespace, #664; an `export` only inside a namespace does not count); the route is `src/resolution/js_ts/cjs.rs`, the binder `src/ast/js_cjs_module_calls.rs`. The declaration must be
a direct statement of the program, unwritten and unshadowed, with one plain relative string literal and a `require`
proved unshadowed at its own occurrence (no declaration, no write, no enclosing `with` body); a member site `m.f(..)` is
also refused when the consumer file writes `m.f`, any `m[..]`, or passes `m` first to `Object.assign`/`defineProperty`/
`defineProperties`/`setPrototypeOf` or `Reflect.set`/`defineProperty`/`deleteProperty`/`setPrototypeOf` (file-wide, by
spelling: a consumer-side stub; this is a partial guard, and other mutation routes such as an alias `n = m; n.f = …`,
`with (m)`, re-acquisition through `require`, reflective or computed mutator calls, or passing `m` to a function stay
under the runtime-mutation rule above); anything else, anonymous exports, class
exports, `exports.default` (not the module value), ESM producers and `new m()` keeps the earlier outcome with no new
edge. A proven site replaces earlier NameOnly or indirect records at that site, as slice L does (an R6 single-owner
method of an unrelated class becomes the Exact export; textual indirect records for the same member stand down for the one
Source record).
An anonymous or module-level caller (#597) is admitted by its own route (`src/resolution/js_ts/anonymous/cjs.rs`, evidence
`src/ast/js_cjs_anonymous.rs`, recorded in the proof index) only for a binding that is a direct top-level `const` or
`var` statement of the program (owner 2026-11-04 admitted `var`; `let` stays out), declared once in the resolved
program scope (hoisted declarations count: a second declaration of the name at program scope, or a `var` of it in a
nested block, loop, `try`, `switch` or labeled statement, is the binder's `duplicate_declaration`; a declaration inside
a nested function does not), with no write resolving to that binding (compound assignment, `++`/`--`, destructuring
targets, bare `delete`, `for (m in/of ..)` heads and writes in nested functions make the binder answer `MayCall`; a
write to a different binding of the same spelling does not count), and with the binding walk from the site reaching
the program scope without another declaration of the name. This is the binder's per-binding proof, distinct from the
file-wide consumer-stub guard on `m.f(..)` above. A declarator in a multi-declarator statement
(`var a = 1, m = require('./x')`) is judged on its own. The shapes are `m(..)`, `m.f(..)`, `f(..)` for
`const f = require('./x').f`, and `f(..)` for `const { f } = require('./x')` / `{ k: f }` (the existing flat-pattern
admission, `js_ts_object_pattern_key`: no rest, default, nested or string-key entry, and every bound name unique in
the pattern). The producer proof is the one above, plus the anonymous boundary's supported-file-environment check. The
route answers only with a certificate; whenever it cannot issue one it returns nothing and the site keeps its earlier
outcome. `let`, inline `require('./x').f(..)` and everything else keep the earlier outcome. Named callers' resolution
route and outcomes are unchanged (the proof index does extract the evidence for every JS/TS site). A module-level call
that runs before its declaration (`var a = m(1), m = require('./x')`) is Exact under the static-binding contract: the
binding never holds another callable.

## JS/TS Bare-Name Resolution (#891)

The resolution ladder's R5 rung binds an unqualified call to the one free function of that
name anywhere in the repository (`free_single`). From a caller parsed as JS/TS/TSX every
cross-file hit reports NameOnly with the same kind and target, never dropped (#891,
`CallGraph::reported_confidence` in `src/resolution/free.rs`): a name match is no binding proof
between JS files. The demotion changes only the reported call-resolution grade: the public resolution
(`resolve_call_site_full`), the navigation score and grade of the call edge (callers, callees
and their evidence; `ego` prints its edges without a grade), the `call-stats` grade counters, the CPG Call/Return edges (and a CHA override
edge minted from such a hit) and the confidence of review findings that come from the call
edge's own grade. Every DataFlow edge and its label (an argument edge stays `exact`), Step 5b
with its guards and seeds, rest and literal transfers, Step 5c, argument-follow, props and every
taint-walk decision are main's: the CPG decides by the binding grade
(`resolve_call_site_binding`, main's Exact). Labelling the data-flow edges of demoted calls is
left to a later slice that carries the grade on each edge. Readers of the call edge's grade by
design: `--min-confidence exact` drops findings graded by it, and the Exact-only slice
algorithms (`barrier_slice`, `spiral_slice`, `threed_slice`, `vertical_slice`) no longer
follow these calls. Same-file, import-proven and non-JS
resolutions are unchanged. See `docs/features/language-coverage/js-ts-known-gaps.md` §1.3.

`x()` after `const x = f(() => ..)`, and `<X />` after `const X = ..`, report NameOnly when a same-file
name match (`local_def`) finds the inline argument. Parentheses and TypeScript assertions around
the initializer or argument are transparent. The declaration also demotes a same-named function it
shadows. Proven React wrappers and followed returned values keep their existing resolution.
The first argument keeps its existing grade when the callee is spelled `memo`, `forwardRef`,
`X.memo` or `X.forwardRef`, regardless of the declaration keyword or wrapper provenance. The same
exception applies when a bare callee directly names a same-file function whose entire body is
`return p` or an arrow expression `p`, with `p` its first simple required parameter. The binding
still uses the existing resolution route, and shadowed functions still report NameOnly.

## Go Import Identity Facts (#1088)

Go import identity facts (#1088, PRs 1b and 1c): the Go dispatch pass builds a module-path directory index
(`src/call_graph/go/import_index.rs`, boundaries in `import_index/modules.rs`; a directory without a `go.mod`
above it is only named by trailing path segments), per-directory inventories (package clause, package-level
names) and, per Go `q.F()` site, the site-local binding of `q` (`src/call_graph/go/import_sites.rs`, one pass
per file over its sites in byte order, the qualifier found by the selector operand's syntax node, so a
comment before the dot is allowed), all serialized on the `CallGraph`. `PRISM_GO_IMPORT_TRACE=1` adds a
`go_import_identity` block to `nav call-stats` (its legacy columns are the shared ladder's answer) and writes
one stderr line naming #1088 for the first site of each NameOnly or Unknown reason. CALLS only: a qualified
type key (`q.T` in a type position) keeps its own lookup. A definitive class (`Exact`, a pool, any drop)
stands only when every premise of one function, `CallGraph::go_unproved_premise`, is proved; else it is
`Unknown(<the first unproved premise>)`. The closed list, in order: `partial_build` (the build is one
complete load: the loader's record `ScopeGraphBuildInputs::go_inventory`, set by `load_repo` alone and never
serialized, its file set, and its process-unique `LoadId` on every parsed file; or a review whose unloaded
siblings were read, below); `module_path_unread` (every `go.mod` prism saw outside `testdata` and `vendor`
gives its module path; a symlinked, unreadable or non-UTF-8 one, or one with no or two `module` lines, is a
loss for the whole repository, but for a readable one without the word `module` below a module with a path, whose
directory no word of another `go.mod` or `go.work` may name: it only takes its directory out of that module, as
hugo's empty one does. Names are compared as written, not through symlinks or letter case; a package that Go takes from
a `replace`, a workspace or `vendor` instead is Exact with or without such a file, see the Go contract above. A directory cut out this way no
longer competes for an import path. Whether the rest of the file is valid is not checked); `path_not_one_to_one` (no path needed a lossy normalisation, such as a
literal backslash); `import_path_not_plain` (every import path the site may bind, its alias spec's or every
default spec's of its file, was read and is plain: each segment without a leading `.` or `_`, not `testdata`
or `vendor`, and made only of ASCII letters, digits and `-._~+`); `inventory_incomplete` (no unread input may
hide a directory or declaration of such an import path); `target_parse_error` (no visible target file with a
parse error); `binding_unknown` (the qualifier's binding is known; a `NameOnly` class carries this doubt as a
reason instead). Unread inputs (`src/repo_loader/go_inventory.rs`) are judged by what they can hide: a `.go`
file (over the size limit, not UTF-8, unreadable, unparsable, or a symlink to a file) its own directory, and
a `_test.go` one only from that directory's `_test.go` callers; a symlink to a directory, an unreadable
directory and a skipped `node_modules`, `target` or `vendor` the subtree at its own path; an entry of unknown
type both; `go.work` its module root; any other file nothing. A root `build` or `dist`, which the loader
skips, is read for the names of Go input only: each directory below it that holds a `.go` file, and the
module path of each `go.mod`. A default import also asks for the packages of the file's other default
imports, since an unread one could carry the name. Losses exist only in a repository with a parsed Go file,
and their identity is the `go-inventory:aggregate` entry of `LoadedRepo::manifest_hashes` (navigation cache
topology), which prism-mcp's freshness probe recomputes from the disk on each check
(`GoInventoryProbe::is_current`: the loader's classifier over its last walk, the root `build` and `dist`
included, which is repeated when the stamp of a directory, manifest, link or refused file it rests on
changed). One manifest walk (`src/repo_loader/manifest_walk.rs`) makes the loader's skip records for the
builds that load no whole tree, and one classifier reads both, so a review gives a definitive class only
where a full load does. A review parses the diff's files only, so it reads the texts of the unloaded `.go`
files of every directory its Go files import (without a `go.mod` above, every directory a trailing part of
the path names), and of the directory of each such file itself, for this index alone
(`src/repo_loader/go_siblings.rs`: each directory once, no graph node, no edge; again for the files a context
round admits): a sibling that declares `F` (`unloaded_declaration`) or carries another package clause makes
the edge `NameOnly` unless its constraint, read with its text, excludes it for the caller, one that cannot be
read or parsed is a loss (a regular file where the directory would be is none), and the texts join the review
cache key as `go-inventory:siblings`. A `--scoped-cpg` review counts its out-of-scope loaded files the same
way. `CallGraph::build` and any build without either record is `Unknown(partial_build)`; a graph that does
not run the pass (`build_skeleton`, `build_direct_subset`, or after `remove_files` or `merge`, until
`apply_go_interface_dispatch` recomputes the facts) has no class and keeps the ladder. Known limits: an
unread directory that holds its own `go.mod` with a module path outside its place is not seen for that path
(read only below `build` and `dist`); a vendor-mode repository with a replaced local copy binds the copy, not
the vendored files the compiler builds; a target file that a review did not load is no graph node, so its
site has no edge.

## Python constructor execution links (#1087, S7)

A source call of a Python class can have an Exact `python_constructor_call` edge
to the class's own `__init__` or the first initializer on a fully read chain of single
repository bases. Inherited links require proved empty intermediate initializer slots and
construction guards throughout the chain, and permit implicit or explicit builtin `object`
as the terminus. The edge belongs to the function that executes the
call, including calls in ordinary class suites executed by that function. The
lexical lookup must reach the calling module. Calls in decorators, parameter
defaults and annotations are excluded. The module binds the name through a
class declaration or a proved import. An imported class needs a unique
repository-root source (`a/b.py` or `a/b/__init__.py`) and unshadowed prefixes.
A same-path sibling of a standalone caller makes the route unproved. A non-root
namesake leaves absolute standard-library imports alone.

A proved bare class binding under the original rule preempts same-name function lookup, including on copies of
a nested call and when the initializer itself is unproved. The calling and
defining modules both need an unambiguous binding, with no later star import,
relevant global declaration, visible rebinding, relevant parse error, or
unproved identifier normalization. Otherwise the ordinary ladder applies. A
builtin spelling must be bound before the outer declaration containing the call.

Relative from-imports, explicit package-initializer re-exports and attributes of imported
modules can add an execution link when an unshadowed import precedes the owning declaration
and loaded regular-package sources prove the route to the class.
Competing module bindings, visible writes, unproved hops and unknown external bases
leave the ordinary resolution answer in place.

The proof needs loaded source for the caller, class, repository bases, and package
initializers and re-export modules along the routes it reads. An unread repository file
elsewhere is unknown, like external code. A failed listing leaves import routes
unproved, and a skipped root directory obstructs its import name. The cache
includes unparsed route obstructions. A skipped root directory contributes to
the key when a loaded Python file imports its name as the first segment.
Native or bytecode package initializers, and package initializers that write, alias, or pass on
`__path__`, obstruct the route. A parse error matters when it contains a name
the proof reads, a star import, or a global or nonlocal declaration. Base lookup
follows explicit re-exports, relative submodule imports and unique star sources.
A package binding for each submodule reached through an attribute must be
consistent with the route.
Only literal string entries establish a closed `__all__`. A global declaration
or a star import leaves the export set open.

The census sees assignments to `C.m` through a name or import and calls to
`setattr`, `patch`, `patch.object` and `patch.multiple` whose target it can read,
including a known class passed to `setattr` or `patch.object` with an unknown slot name.
The reader of patch targets follows literals, f-strings without a conversion or format
specification, `+`, and names bound to such values. It takes every value bound to a name in its
scope, without order (a value that was overwritten counts too), and does not read `%`,
`.format` or `+=`. A receiver is known by its spelling as an imported module and class.
Other writes are outside the census.
Writes in product code apply repository-wide. A visible write in a test file
applies throughout that file, including its helpers and fixture consumers.
Changes to class slots cover the affected class, its subclasses and classes
using the affected metaclass. The added import routes also check module-name
writes in other test files. Class-method proofs check writes to the method
slot in any loaded test file. The original bare-name rule confines test
writes to the test file for impact analysis.
The proof checks repository metaclasses for decorators and custom `__call__`, `__new__`, `__prepare__` or
`mro`, and refuses subscripted bases with repository-defined `__class_getitem__`
or metaclass-defined `__getitem__`, and subscripted repository metaclasses with
`__class_getitem__`. Bases supplied by instances with `__mro_entries__` are
also refused. A class's own `__init_subclass__` applies to its subclasses.
A class-creation hook may read or act on
literal unprotected attributes and delegate to the same hook via `super()`.
An unproved escape of the class or its namespace blocks the link. The same
proof applies to descriptor hooks discovered through class attributes,
factories, arguments and re-exports. A call or decorator that could produce a
descriptor through a known repository source requires that source to be loaded.
Enum member lookups and known generated construction paths are excluded. For a
known ABC lineage, each abstract name needs a concrete binding in Python's method
resolution order. Decorated overrides and class-body assignments can supply that binding.
The link describes the initializer selected by construction dispatch. An exception
before initialization can still prevent that initializer from executing.
The initializer must be one plain, unconditional, synchronous, non-generator initializer. Each
decorator on the called class or a repository base must be identified through its
import from outside the repository and be one of a short list (`dataclass`,
`final`, `total_ordering`, ...).
For the original own-initializer rule, a base from outside the repository, other than an
enum, is taken not to replace `__init__` or the way an instance is made.

The target-keyed incoming index is the inverse of the forward execution links
and serves navigation, the scoped CPG planner, and constructor argument binding. Call and
reverse Return edges carry structural reachability. Ordinary call arguments and returns use
the binding resolver. Class calls use a dedicated fixed-positional argument rule and retain the
site and argument slot with each edge. Taint diff
dependence follows ordinary caller paths. Suppressing an incorrect ordinary target
can remove a finding that depended on that target. To query an initializer when several share the
same name, use its definition location. MCP caller and callee rows show the
target's declaring class at each hop and keep the call spelling in the evidence.

A call through `C.m(..)` or `mod.C.m(..)` can resolve exactly to one unconditional built-in
`@classmethod` or `@staticmethod` using the constructor class routes and a fully read chain of
single bases. Visible slot writes, competing definitions and unproved dispatch retain the ordinary
resolution outcome. A proved class method reserves the first formal for the class, while a proved
static method binds from formal zero regardless of its name.

In a method of a class at module level, `super().m(..)` without arguments never targets that method
or another method of the same class node (file and byte span). The method of one class above, the
*holder*, is the only target, Exact with kind `python_super_call`, when the way from the caller's
class `K` to the holder is proved (`constructors/super_targets.rs`):

- **The way.** From `K` it goes up one base at a time while a class has one base. From the first
  class with several bases (`K` included) it is that class's method order (C3,
  `constructors/class_order.rs`). Building the order reads classes past the holder. No order is
  built when a base has several possible classes or an unread origin, a class is rebound by a
  visible write, or C3 cannot keep all bases. `object` written last is left out. Before another
  base it prevents an order. `typing.Generic[..]` is left out when a later subscripted
  repository base brings a known `Generic` or `Protocol` along.
- **Every class on the way** is at module level, has no type parameters and no class keyword but
  `metaclass=abc.ABCMeta`, and no visible write replaces the name or the class or assigns its
  `__bases__`. A subscription, including one read through an alias, needs a known origin.
  The hook check looks for `__class_getitem__` on loaded ancestors and treats computed bases or
  aliases of unread expressions as doubtful. Unloaded named classes and visible replacements of
  named classes are exempt from this hook check.
- **Every class before the holder** does not bind `m`, and each of its repository bases is the one
  that the route of a single base proves. A body that binds `__eq__` with no explicit `__hash__`
  masks inherited hashing. The holder has one unconditional plain, `@classmethod` or
  `@staticmethod` `def`.
- **A class from outside the repository before the holder** may have the method. When all outside
  entries have known effects, the lookup can pass `Generic`, `ABC` or `Protocol` for names they
  leave alone. The name lists include `Generic`'s subscription hook and `Protocol`'s initializer,
  subclass hook and type metadata. A direct protocol base can also populate slots at class creation.
- **Class decorators** are identified through their import. `final`, `unique`, `trait` and
  `mypyc_attr` count for no name. `total_ordering` may add the four order methods and `dataclass`
  the `__x__` names but `__post_init__`: a class before the holder must not get `m` that way, and the
  holder keeps what its body defines. `dataclass` options must be supported boolean keywords.
  `slots=True` and `weakref_slot=True` refuse the class, and inherited constructor links through
  `dataclass` require `init=False`. `django.utils.deconstruct.deconstructible` (from outside, or
  from `django/utils/deconstruct.py`) replaces `__new__` and `deconstruct`. Any other decorator
  refuses the class. Constructor links keep their own, shorter list.

**Bases through re-exports.** Where the class routes of #1087 prove no base, every class the name
can stand for is sought: through a module's one unconditional `class` or `from` import and each of
its unconditional module-level star imports, whatever `__all__` and statement order say. All have to
be one class node. Every module asked, its star sources, and every `__init__.py` above them must
neither bind nor be given `__getattr__`, `__path__`, `__package__`, `__spec__` or `__name__`. A star
source must have no `__all__` or one plain list or tuple without dunder names. The wide reading
also refuses those files for any use of `sys.modules` (including aliased `sys` or an import of
`modules` from `sys`), or of `__path__`, `__spec__`, `__package__`, `__import__` or `meta_path` as
identifiers or attribute names. The file containing the class must pass that same syntax check
for a relative import. A caller's own file with a star import stays refused, and writes are
followed through stars past `__all__`. Constructor and class-method links use the narrower
reading. As with a base imported by name (#1279), the reader cannot see writes through helpers
or dictionaries, import hooks, or `sys.modules` changes in other files. Further limits include a
dunder appended elsewhere to a source's `__all__`, a class statement that fails, a lazy class or
a star-imported `__path__` before an explicit import, and a deleted file in a diff-scoped build.

**Subclasses.** A loaded class with several bases below `K` can put another class between `K` and
its base. With its method order read, lookup continues after `K` and the first class that may
bind `m` must be the holder. The reader checks package attributes before submodules and tracks
wildcard imports that can shadow earlier bindings or provide names through module `__getattr__`.
Class-body lookup uses value-producing bindings before the header. A nested class name with
another binding is unread.

Unread bases matter only for subclasses the reader reaches using known base links or names in
unread expressions. Without a complete order, only proved base links place classes surely above
the holder. A class that may bind `m` withholds the target when it may intervene, and a descendant
is exempt only through a chain of proved direct bases to `K`. With two paths to the holder, the
check applies the same name-specific effects to outside classes. A listed decorator counts for
the names it can set, and an unknown one for every `__x__` name. Base, order and cached method
checks retain the files they read for scoped builds.

`__new__` keeps the narrower rule: the holder and every class above it have a plain header (no
decorator, class keyword or type parameter) and at most one base each, ending at a class with no
explicit base or an unshadowed builtin base with metaclass `type`.

Calls written `super(C, x)`, calls in classes inside functions and names mangled by two leading
underscores get no certain target. Known limits: a class-body alias (`f = A.f`) makes Python run a
`super()` of `A` from another class; a disagreeing subclass in a file that is not loaded is not
seen; nor are a write under a computed name (`setattr(Base, name, f)`), a class built at run time,
or `__bases__` assigned on a class that only then comes below `K`. An unknown decorator on a sibling
may set an ordinary name; a metaclass may have its own `mro()` or `__getitem__`; a class from
outside may itself inherit the holder; an `__init_subclass__` may assign the method.
Remaining limits cover parameter-driven bases, reserved decorator slots such as `__final__`,
`__dataclass_fields__` and `__dataclass_params__`, forks at the accepted Django path, writes such as
`abc.ABC = Shim`, package attributes installed by imports and copied by a star import, class-body
`nonlocal`, indirectly inherited protocol hooks, `__mro_entries__`, and calls that return a base
without naming it. The reader can withhold for two harmless conditional arms or an outside class
written before the caller (`src/resolution/python/super_call_cases.json`).

## `super.m()` in Java, JavaScript and TypeScript (#1331)

`super.m()` starts its lookup above the class `K` around the call, so a method of `K` is never its
target. `src/resolution/super_calls.rs` computes an index of these calls first in
`recompute_indirect_calls`; it is applied last in a full resolution (`admit_super_call`), after the
ladder. The kind is `super_call`. Python has its own rule (`super()`, above).

The lookup uses one budget for the call. When the budget runs out or the way up cannot
be read, the ladder can supply possible targets after excluding the calling class's methods.
Only the function that runs the call can get an Exact target. An enclosing function that
also lists a nested class's call gets NameOnly.

JS/TS (`super_calls/js_ts.rs`, syntax in `src/ast/js_ts/super_calls.rs`): `extends` is a
plain class name or an import whose module route and export facts lead to one class.
Star exports agree when they lead to the same class. A competing value export blocks the
lookup. An ambient export claims its own name. An unread export claim leaves a known
target possible. Static calls look at static members, and a static field uses the
ladder's possible targets. A base decorator, parse error, computed or escaped member name
that cannot be matched, or static block on any class from caller to target prevents
certainty. The prototype guard checks class files and the modules that pass the
class on for `setPrototypeOf`, `__proto__` and `prototype`, including escaped
identifiers. Static calls also lose certainty for writes or deletes of the called
key on any receiver, writes or deletes of a nonliteral key on a named class along
the path, and calls to `defineProperty`, `defineProperties`, `Object.assign`,
`Reflect.set` or `Reflect.deleteProperty` with such a class as the first argument.
The guards are limited to these files and can miss writes through aliases.
A decorator on the calling class does not by itself change the result.

Java (`super_calls/java.rs`, syntax in `src/ast/java.rs`): a type name is looked up in the
enclosing blocks, switch groups and classes, then the single imports, package and on-demand
imports. The lookup reads anonymous classes, enum constants, `Outer.super.m()` and
`I.super.m()`. It computes which signatures accessible methods override before filtering
by argument count. An abstract redeclaration hides the overridden method and supplies
no target. Exact uses one of three proofs.

1. For a call without arguments, take the nearest zero-parameter method on a read class path.
2. If the caller passes its parameters unchanged and in order, take the unique matching
   fixed-arity method when no nearer class has an accessible method of the same name and
   applicable arity. A class target needs a read path to its declaration. An interface target
   needs a complete hierarchy and no potentially overriding candidate before it.
3. Take the one accessible method that accepts the argument count when the class chain is
   read to `Object` and every visited interface is read. An unread or platform ancestor
   rules out this proof, as does a competing method of `Object`.

Calls with explicit type arguments can use only proof 3.

Forwarding needs type identity as well as matching spelling. Type parameters need a
direct binding through the class headers. For an unloaded type, the proof can use matching
single-type imports, a known `java.lang` name in files without on-demand imports, or the
shared scope of top-level classes in one file. A same-package type outside the repository
can still hide a `java.lang` name. Member types are excluded from the written-type proof.
A type from an uncertain source folder gives only NameOnly.

The platform member-type table is keyed by fully qualified type name and includes
inherited public and protected members through Java 21. The members of unlisted
platform types are unknown. Private member types are never inherited, and package
members are inherited only within the package. Body syntax errors can prevent certainty
when a brace is missing or the parse error could hide a method.

Known limits include a calling-class decorator that swaps prototypes, a base bound as
`const Base = class { … }`, `(super.m)()`, escapes in call names, calls in field initializers and
static blocks, and Java wildcard imports of platform types. JS mixins, `extends ns.Base`,
CommonJS, object literals, `super.m.call(..)` and `super["m"](..)` are also outside this lookup.

Limit: a review loads the files with a method of the called name, not a class between without it;
the call then has no target from here.

## `this.f.m()` on a field whose class is written (JS/TS)

Prism reads the type annotation on `f` or on a parameter property such as
`constructor(private f: C)`. An unannotated field initializer or
parameter-property default of the form `new C()` also supplies the class. An annotation can
name `C`, `C<T>`, or one of those types unioned with `null` or `undefined`. Prism follows
module imports and readable re-exports to a single class, including
`import type`. Type arguments do not participate in member lookup.
Every file from caller to target, including re-exports and bases, must be a
TypeScript source (`.ts`, `.tsx`, `.mts` or `.cts`, excluding declaration files).

The lookup starts at the enclosing instance class, including inside lexical arrow functions.
An earlier single Exact target takes precedence. The field proof applies to the caller within the
class, including the method that encloses an anonymous arrow. It takes the nearest declaration of `f` along readable bases, then looks up `m` on the class
written for that field. Each walk examines at most 16 classes. A readable instance method
body or eligible arrow-valued field produces one Exact `field_typed` target. The lookup uses the
class as written and ignores control-flow narrowing, subclass overrides and later writes to
`f`. Decorators on either class are allowed. A decorator on the arrow-valued member itself
still prevents the proof. The implementation reuses the `super.m()` index and module reader
(`src/resolution/super_calls/js_ts/field.rs`, syntax in `src/ast/js_ts/field_class.rs`).

The existing resolution ladder handles casts, multi-field receivers, static callers, an explicit
`this` parameter and ordinary nested functions.
Type aliases, interfaces, type parameters, qualified type names, import-equals and unions
with a second class are outside the lookup. A nearer type declaration, conflicting type
declarations on the export route, a duplicate field or an accessor or method in place of `f`
can also stop it. A signature, accessor, abstract member or overload in place of `m`, or an
unreadable base before `m` is found, prevents an Exact target from this rule. The member lookup
also stops at a provider class or base with a parse error or a static block. The separate
constructor assignment rule can still resolve a field declared with an interface type.
Each visited class is checked for same-name type declarations in its own file. The arms
of a switch share one type scope for shadowing and local class merges. A namespace-local
import-equals alias shadows an outer type of the same name. Outer type names require
each enclosing namespace to have a single declaration in a closed scope, including
the outer name of a dotted declaration. A top-level script namespace can merge across
files. Quoted constructor names also introduce parameter properties. Escaped class keys
stop the lookup. For an arrow-valued field `m`, the declaring class must have no public
property occurrence of `m` inside a write target, including assignment, destructuring
and loop targets and the operands of `++`, `--` and `delete`, regardless of receiver or
syntax wrappers. An escaped property write counts as an unknown key, and so does `this` as
an argument of an `Object` or `Reflect` function, as in `Object.assign(this, ..)`. Private field names are read only from the enclosing class,
and private method names are outside this lookup.

An explicit type-only export claims its name before star exports. Both class walks keep
the original caller's project. A non-relative hop from another file requires a path row
certified by that project. Method results are kept per caller file because the caller's
own imports can use that file's route. Each relative hop must agree with the strict
module route (rule F), including re-exports. The route builder adds one row per distinct
missing relative hop reached by the bounded field walk, using the existing repository
snapshot. A missing, ambiguous or different strict target leaves the ladder's answer
in place.

## `this.m()` in a TypeScript instance member (#1086)

In `.ts` and `.tsx` sources, including inside lexical arrows, Prism starts the
`this.f.m()` member lookup at the class around the call. The first class that declares `m`
decides, including a concrete method in the enclosing abstract class. A field, parameter
property, accessor, abstract signature or overload can hide an inherited method without
supplying a target. An earlier single Exact target takes precedence.

Exact (`self_receiver`) means the one callable that the written class of `this` and its proven
base chain bind, independent of subclass overrides and runtime changes. The walk examines up
to 16 classes and uses the field rule's strict module routes, including readable re-exports.
A base absent from the review's loaded files stops the walk. The file of a base is the
one that the module route of an import names, with the limits of that route: the same file as for a
plain imported function or `super.m()` at that place.

Static members, static blocks and plain JavaScript use the earlier ladder. A merged namespace
can declare a static member, and a competing `base.js` beside `base.ts` makes the imported
base uncertain. The rule also leaves `this.constructor()` to the earlier ladder. The walk
stops at bases reached through a workspace package, `require`, a mixin or `extends N.Base`.
The earlier same-file ladder can still report an incorrect Exact for a called getter or for a
base method hidden by a field or parameter property.

## JavaScript and TypeScript `new C()` links (#892)

`new C()` gives one Exact link (`js_constructor_call`) from the function that holds it to the
class's own `constructor`, read by navigation (callers, callees, MCP, `module-deps`, `repo-map`,
`onboard`, `call-stats`). The links are in `ProofIndex::constructors`
(`src/resolution/js_ts/constructors.rs`, syntax in `src/ast/js_ts/new_sites.rs`), beside and not in
`CallGraph::calls` and `callers`: seeds, data flow, graph edges, `ego` and review findings do not
see them. Exact names the constructor that runs if the binding lookup succeeds, using the same
module route as ordinary JS/TS calls. A lookup before the class is initialized throws a
`ReferenceError`.

The binding proof models source declarations and writes in their own file. Classic scripts can
rewrite the class from another script or through indirect `eval` at runtime. For imports, the
proof uses the provider's source ESM export, so a CommonJS property overwrite such as
`exports["C"] = D` after lowering, or a write through a separate consumer's `require`, is outside
the proof.

A site in a type, in a signature without a body or in a `declare` leaves no code and has no caller.
Known limits: a `new C()` in the heritage of a class in a declaration file (`.d.ts`) still gets a
link, and code after a variable that is named `declare`, when only a comment with a line break
separates them, is read as a `declare` and gets none.

A link exists only if all of these hold; a refused site gets the first failing reason and no link,
also no uncertain one.

1. The `constructor` field is a bare identifier (`not_a_plain_name`).
2. The name is bound to a `class_declaration` at module level (directly in the program or an
   `export` statement there) that is never written, or to an `import` (`outside_name`,
   `not_module_level`, `not_a_class`, `unclear_binding`). A type-only import declares no value
   (`outside_name`); an abstract class is `not_a_class`.
3. An import is a default or named value import with a relative path (`not_relative`); its route
   row is a file with `RouteProof::Relative` (`module_unproved`; `a.js` beside `a.ts` is ambiguous),
   and the class that module exports lies in that file (`export_unproved`).
4. The class is a clean class span, undecorated, without a parse error (for an import, its file
   neither), never written by decoded spelling, and its file has no direct `eval`
   (`class_unproved`). Proved once per class.
5. Exactly one non-static `constructor` method with a body, alone on its line among the callables
   of that name. An instance getter, setter, async method or generator named `constructor`
   invalidates the proof (`no_own_constructor`).
6. The caller is the nearest callable, or the module. Sites directly in a class field initializer,
   static block, computed member key or member decorator have no caller (`no_caller`). An object
   literal's computed key belongs to its enclosing callable or, outside every callable, to the module. A callback without
   a name inside a class belongs to the nearest named callable around it, as ordinary calls do.

`call-stats` adds `js_new: {sites, linked, refused}` when there is a `new`, and `--dump-sites` has
one `js_constructor_site` row per `new_expression`: a target or a reason. Not covered: values into
constructors, `super(..)`, inherited constructors, re-exports, `export { A }`, configured paths,
packages and namespaces.
