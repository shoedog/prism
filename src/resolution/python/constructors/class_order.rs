//! Python's method order (C3) over several bases.
//!
//! A base is read when the reader of `super_subclasses` finds exactly one class, or exactly one
//! name from outside the repository, and nothing unread. A class from outside is a leaf, compared
//! by module and name. The order of a class is read once.

use super::super_subclasses::{Bases, Subclasses};
use super::super_targets::ClassKey;
use std::collections::BTreeSet;
use std::rc::Rc;
use tree_sitter::Node;

/// One entry of a method order.
#[derive(Clone, PartialEq, Eq)]
pub(super) enum Entry<'a> {
    Class(ClassKey<'a>),
    /// A class from outside the repository: module and name.
    Outside(String, String),
}

impl Entry<'_> {
    /// Whether the lookup of `name` can go past this class from outside, which stands in `order`
    /// before the holder.
    pub(super) fn passes(&self, order: &[Entry<'_>], name: &str) -> bool {
        matches!(self, Entry::Outside(module, member)
            if outside_binds(module, member, name) == Some(false))
            && order.iter().all(|entry| match entry {
                Entry::Class(_) => true,
                Entry::Outside(module, member) => outside_binds(module, member, name).is_some(),
            })
    }

    /// `typing.Generic`, or `Protocol`, which is below it.
    fn is_generic(&self) -> bool {
        matches!(self, Entry::Outside(module, name)
            if matches!(module.as_str(), "typing" | "typing_extensions")
                && matches!(name.as_str(), "Generic" | "Protocol"))
    }
}

pub(super) fn outside_binds(module: &str, member: &str, name: &str) -> Option<bool> {
    let generic = matches!(
        name,
        "__init_subclass__"
            | "__class_getitem__"
            | "__doc__"
            | "__module__"
            | "_is_protocol"
            | "__slots__"
            | "__firstlineno__"
            | "__static_attributes__"
    );
    let abc = matches!(
        name,
        "__slots__"
            | "__abstractmethods__"
            | "_abc_impl"
            | "__doc__"
            | "__module__"
            | "__firstlineno__"
            | "__static_attributes__"
    );
    match (module, member) {
        ("typing", "Generic") => Some(generic),
        ("abc", "ABC") => Some(abc),
        ("typing" | "typing_extensions", "Protocol") => Some(
            generic
                || abc
                || matches!(
                    name,
                    "__init__"
                        | "__subclasshook__"
                        | "__non_callable_proto_members__"
                        | "__annotate_func__"
                        | "__annotations_cache__"
                        | "_is_runtime_protocol"
                        | "__parameters__"
                        | "__protocol_attrs__"
                ),
        ),
        _ => None,
    }
}

// Python 3.13 Lib/typing.py: Generic's subclass hook, Protocol.__init_subclass__,
// _ProtocolMeta and runtime_checkable add slots alongside the usual type metadata.
pub(super) fn protocol_slot(name: &str) -> bool {
    matches!(
        name,
        "__init__"
            | "__subclasshook__"
            | "_is_protocol"
            | "_is_runtime_protocol"
            | "__parameters__"
            | "__orig_bases__"
            | "__protocol_attrs__"
            | "__non_callable_proto_members__"
            | "__abstractmethods__"
            | "_abc_impl"
            | "__dict__"
            | "__weakref__"
            | "__annotations__"
            | "__annotate_func__"
            | "__annotations_cache__"
            | "__doc__"
            | "__module__"
            | "__firstlineno__"
            | "__static_attributes__"
            | "__type_params__"
    )
}

/// One base of a class statement.
pub(super) struct Direct<'a> {
    pub(super) node: Node<'a>,
    /// What it stands for, when that is read.
    pub(super) read: Option<Entry<'a>>,
    /// Every class it may stand for.
    pub(super) classes: Vec<ClassKey<'a>>,
    pub(super) subscripted: bool,
    pub(super) unread: bool,
    pub(super) computed: bool,
}

impl<'a> Direct<'a> {
    pub(super) fn new(node: Node<'a>, bases: &Bases<'a>) -> Self {
        let only_class = bases
            .classes
            .iter()
            .next()
            .filter(|_| bases.classes.len() == 1);
        let only_outside = bases
            .outside
            .iter()
            .next()
            .filter(|_| bases.outside.len() == 1);
        let read = match (only_class, only_outside) {
            _ if !bases.unread.is_empty() => None,
            (Some(&class), None) if bases.outside.is_empty() => Some(Entry::Class(class)),
            (None, Some((module, name))) if bases.classes.is_empty() => {
                Some(Entry::Outside(module.clone(), name.clone()))
            }
            _ => None,
        };
        Self {
            node,
            read,
            classes: bases.classes.iter().copied().collect(),
            subscripted: bases.subscripted,
            unread: !bases.unread.is_empty()
                || bases.classes.is_empty() && bases.outside.is_empty(),
            computed: bases.computed,
        }
    }
}

/// The method order of one class.
pub(super) struct Order<'a> {
    /// `None` when a base is unread or no order keeps them all.
    pub(super) entries: Option<Vec<Entry<'a>>>,
    /// Failure in this class's own bases or in their C3 merge. A missing parent order is
    /// checked at that parent, since the holder can end the lookup before its bases matter.
    pub(super) refusal: Option<OrderRefusal>,
    /// The files of every class in it and above it, also when it could not be built.
    pub(super) files: BTreeSet<String>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum OrderRefusal {
    Unproved,
    Cycle,
}

impl<'a> Subclasses<'a> {
    pub(super) fn order(&mut self, class: ClassKey<'a>) -> Rc<Order<'a>> {
        if let Some(order) = self.orders.get(&class) {
            return order.clone();
        }
        let mut files = self.files_above(class);
        // A class that stands above itself has no order.
        let cycle = Order {
            entries: None,
            refusal: Some(OrderRefusal::Cycle),
            files: files.clone(),
        };
        self.orders.insert(class, Rc::new(cycle));
        let (entries, refusal) = match self.entries(class, &mut files) {
            Ok(entries) => (entries, None),
            Err(reason) => (None, Some(reason)),
        };
        let order = Rc::new(Order {
            entries,
            refusal,
            files,
        });
        self.orders.insert(class, order.clone());
        order
    }

    fn entries(
        &mut self,
        class: ClassKey<'a>,
        files: &mut BTreeSet<String>,
    ) -> Result<Option<Vec<Entry<'a>>>, OrderRefusal> {
        if self.unproved_class(class) {
            return Err(OrderRefusal::Unproved);
        }
        let direct = self.classes[&class].direct.clone();
        let mut alternatives = false;
        let mut parents = Vec::new();
        for (at, base) in direct.iter().enumerate() {
            if self.unproved_base(base, files) {
                return Err(OrderRefusal::Unproved);
            }
            let Some(entry) = base.read.clone() else {
                alternatives = true;
                continue;
            };
            match &entry {
                // Every class ends in `object`: before another base Python refuses it.
                Entry::Outside(module, name) if (&**module, &**name) == ("builtins", "object") => {
                    if at + 1 < direct.len() {
                        return Err(OrderRefusal::Unproved);
                    }
                    continue;
                }
                // `Generic[..]` leaves the bases when a later one brings `Generic` along.
                Entry::Outside(module, name)
                    if (&**module, &**name) == ("typing", "Generic")
                        && base.subscripted
                        && self.brings_generic(&direct[at + 1..]) =>
                {
                    continue;
                }
                _ => {}
            }
            parents.push(entry);
        }
        if alternatives {
            return Ok(None);
        }
        let mut sequences = Vec::new();
        let mut missing = false;
        for parent in &parents {
            match parent {
                Entry::Class(key) => {
                    let order = self.order(*key);
                    files.extend(order.files.iter().cloned());
                    if order.refusal == Some(OrderRefusal::Cycle) {
                        return Err(OrderRefusal::Cycle);
                    }
                    if let Some(entries) = &order.entries {
                        sequences.push(entries.clone());
                    } else {
                        missing = true;
                    }
                }
                outside => sequences.push(vec![outside.clone()]),
            }
        }
        if missing {
            return Ok(None);
        }
        merge(Entry::Class(class), sequences, parents)
            .map(Some)
            .ok_or(OrderRefusal::Unproved)
    }

    /// One of `later` is a subscripted class of the repository below `Generic`, whose alias is
    /// one of `typing`. A class from outside before `Generic` (`list`) gives another alias.
    fn brings_generic(&mut self, later: &[Direct<'a>]) -> bool {
        later.iter().any(|base| {
            let Some(Entry::Class(key)) = base.read else {
                return false;
            };
            base.subscripted
                && self.order(key).entries.as_ref().is_some_and(|order| {
                    order
                        .iter()
                        .find(|entry| {
                            matches!(entry, Entry::Outside(module, name)
                                if (module.as_str(), name.as_str()) != ("abc", "ABC"))
                        })
                        .is_some_and(Entry::is_generic)
                })
        })
    }
}

/// The order of `class`: itself, then the merge of the orders of its bases, `sequences`, and of
/// the bases as written, `direct`. `None` when no order keeps them all.
pub(super) fn merge<T: Clone + PartialEq>(
    class: T,
    sequences: Vec<Vec<T>>,
    direct: Vec<T>,
) -> Option<Vec<T>> {
    let mut order = vec![class];
    let mut sequences: Vec<_> = sequences.into_iter().map(Vec::into_iter).collect();
    sequences.push(direct.into_iter());
    while sequences.iter().any(|seq| seq.len() != 0) {
        let next = sequences
            .iter()
            .filter_map(|seq| seq.as_slice().first())
            .find(|head| {
                !sequences
                    .iter()
                    .any(|seq| seq.as_slice().iter().skip(1).any(|item| item == *head))
            })?
            .clone();
        order.push(next.clone());
        for seq in &mut sequences {
            if seq.as_slice().first() == Some(&next) {
                seq.next();
            }
        }
    }
    Some(order)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[test]
    fn python_typing_base_slot_inventory() {
        let generic = [
            "_is_protocol",
            "__slots__",
            "__firstlineno__",
            "__static_attributes__",
        ];
        let protocol = [
            "__init__",
            "__subclasshook__",
            "__non_callable_proto_members__",
            "__annotate_func__",
            "__annotations_cache__",
        ];
        let mut missing = Vec::new();
        for (module, class, slots) in [
            ("typing", "Generic", &generic[..]),
            ("typing", "Protocol", &protocol[..]),
            ("typing_extensions", "Protocol", &protocol[..]),
        ] {
            assert_eq!(outside_binds(module, class, "go"), Some(false));
            for slot in slots {
                if outside_binds(module, class, slot) != Some(true) {
                    missing.push((module, class, slot));
                }
            }
        }
        assert!(missing.is_empty(), "{missing:?}");
    }

    /// `merge` over `name: bases` statements, the last class asked for its order.
    fn order(hierarchy: &str) -> Option<String> {
        let mut orders: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        let mut last = None;
        for class in hierarchy.split(';') {
            let (name, bases) = class.split_once(':')?;
            let name = name.trim();
            let bases: Vec<&str> = bases.split_whitespace().collect();
            let sequences = bases.iter().map(|base| orders[base].clone()).collect();
            let order = merge(name, sequences, bases)?;
            orders.insert(name, order);
            last = Some(name);
        }
        Some(orders[last?].join(" "))
    }

    /// The expected orders are `__mro__` of Python 3.13 without `object`.
    #[test]
    fn python_method_order_matches_python() {
        let hierarchies = [
            ("A: ; B: A", Some("B A")),
            ("A: ; B: ; C: A B", Some("C A B")),
            ("R: ; A: R; B: R; C: A B", Some("C A B R")),
            ("R: ; A: R; B: R; C: A; D: C B", Some("D C A B R")),
            (
                "O: ; A: O; B: O; C: O; D: O; E: O; K1: C A B; K3: A D; K2: B D E; Z: K1 K3 K2",
                Some("Z K1 C K3 A K2 B D E O"),
            ),
            (
                "F: ; E: ; G: ; B: E F; D: ; C: D G; A: B C",
                Some("A B E F C D G"),
            ),
            ("A: ; B: A; C: A; D: B C; E: C; F: D E", Some("F D B E C A")),
            ("X: ; Y: ; A: X Y; B: Y; C: A B", Some("C A X B Y")),
            ("R: ; M: ; A: R; B: M A R", Some("B M A R")),
            // Python: "Cannot create a consistent method resolution order".
            ("X: ; Y: ; A: X Y; B: Y X; C: A B", None),
        ];
        for (hierarchy, expected) in hierarchies {
            assert_eq!(order(hierarchy).as_deref(), expected, "{hierarchy}");
        }
    }
}
