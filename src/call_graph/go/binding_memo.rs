//! What the names of one file denote, asked for many calls of one caller.

use crate::ast::go::qualifier_scope::{Descent, GoBinding, GoFileBindings};
use crate::ast::ParsedFile;
use std::cell::RefCell;

/// The declaration that a name of one file denotes at a byte.
pub(crate) trait NamesAt {
    fn binding(&self, name: &str, byte: usize) -> GoBinding;
}

/// `binding_at` with what its queries share: asked alone, each reads the whole file block.
pub(crate) struct NameMemo<'f>(RefCell<(GoFileBindings<'f>, Descent<'f>)>);

impl<'f> NameMemo<'f> {
    pub(crate) fn new(file: &'f ParsedFile) -> Self {
        Self(RefCell::new((
            GoFileBindings::new(file),
            Descent::new(file),
        )))
    }
}

impl NamesAt for NameMemo<'_> {
    fn binding(&self, name: &str, byte: usize) -> GoBinding {
        let (bindings, descent) = &mut *self.0.borrow_mut();
        bindings.binding(name, byte, descent.path(byte))
    }
}
