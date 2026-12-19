//! Site-local binding of a Go identifier (go-calls slice 1, PR 1a; issue #1088).
//!
//! `binding_at(file, name, byte)` answers which declaration `name` denotes at
//! `byte` by Go's scope rules (spec, "Declarations and scope"): a constant or
//! variable declared in a function is visible from the END of its ConstSpec,
//! VarSpec or ShortVarDecl (so in `lib := lib.New()` the right side reads the
//! import), a local type from its identifier, a parameter, result or receiver in
//! the function body, a type parameter from the function's name, an if/for/switch
//! init-statement name through the whole statement (the `else` branch included),
//! a range variable in the loop body, a type-switch name in clause bodies and a
//! select-receive name in its clause. A `:=` that names a variable already
//! declared in the same block (the function's parameters share the body's block)
//! redeclares nothing. Labels and field names bind nothing.
//!
//! Nothing nearer: the file block. A package-level declaration of this file binds
//! the name (Go rejects an import of the same name in the package, so no import is
//! then looked up); an explicit alias spec binds it; otherwise the readable default
//! specs are the candidates, of which the one whose provider clause is the name
//! binds it (decided with module facts, PR 1b; the path's last segment is never
//! read). A parse error in the enclosing top-level declaration (or in the import
//! declarations, for a file-block answer) is `Unknown`, never a proved import.
#![cfg_attr(not(test), allow(dead_code))] // consumed by PR 1c; tests read it now

use crate::ast::ParsedFile;
use std::ops::Range;

/// Kind of a package-level declaration of the queried file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum GoTopKind {
    Func,
    Var,
    Const,
    Type,
}

/// Why the walker cannot answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum GoUnknownReason {
    /// The top-level declaration enclosing the byte holds a parse error.
    ParseError,
    /// An import declaration (or a parse error among them) leaves the file block unread.
    ImportParseError,
    /// Two explicit aliases, or an alias beside a package-level declaration, share the name
    /// (invalid Go).
    Conflict,
}

/// Which declaration a name denotes at a byte.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum GoBindingKind {
    /// The explicit alias of spec `n` (index into `go_import_specs()`).
    ImportAlias(usize),
    /// No nearer declaration and no alias: the name is an import iff one of these readable
    /// default specs has a provider whose clause is the name (PR 1b); else it is not one.
    ImportDefault(Vec<usize>),
    /// A parameter of the enclosing function or method declaration.
    Parameter,
    /// A named result of the enclosing function or method declaration.
    NamedResult,
    /// The method receiver.
    Receiver,
    /// A parameter of an enclosing function literal.
    ClosureParameter,
    /// A named result of an enclosing function literal.
    ClosureResult,
    /// A type parameter of the enclosing function, method receiver or generic type.
    TypeParameter,
    /// A `:=` local in a block.
    ShortVar,
    /// A `var` local.
    Var,
    /// A `const` local.
    Const,
    /// A local `type` declaration.
    LocalType,
    /// A `:=` name of an if/for/switch init statement.
    InitStatement,
    /// A `for .. := range` variable.
    Range,
    /// A `case x := <-ch:` name.
    SelectReceive,
    /// A `switch x := v.(type)` name.
    TypeSwitch,
    /// A package-level declaration of this file.
    PackageLevel(GoTopKind),
    /// Nothing in this file binds the name (another file's package-level declaration or the
    /// universe may).
    Unresolved,
    /// The walker cannot answer.
    Unknown(GoUnknownReason),
}

/// The answer of `binding_at`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct GoBinding {
    pub(crate) kind: GoBindingKind,
    /// Byte span of the declaring identifier (of the spec, for `ImportAlias`); `None` for
    /// `ImportDefault`, `Unresolved` and `Unknown`.
    pub(crate) decl: Option<Range<usize>>,
}

impl GoBinding {
    /// A declaration nearer than the file block binds the name (it is no import here).
    pub(crate) fn is_local(&self) -> bool {
        !matches!(
            self.kind,
            GoBindingKind::ImportAlias(_)
                | GoBindingKind::ImportDefault(_)
                | GoBindingKind::PackageLevel(_)
                | GoBindingKind::Unresolved
                | GoBindingKind::Unknown(_)
        )
    }
}

/// Which declaration `name` denotes at `byte` of the Go file `file`.
pub(crate) fn binding_at(file: &ParsedFile, name: &str, byte: usize) -> GoBinding {
    let _ = (file, name, byte);
    unimplemented!("binding_at: PR 1a, not implemented yet")
}
