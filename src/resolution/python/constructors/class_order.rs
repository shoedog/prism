//! Python's method order (C3) over several bases.
//!
//! A base is read when the reader of `super_subclasses` finds exactly one class, or exactly one
//! name from outside the repository, and nothing unread. A class from outside is a leaf, compared
//! by module and name. The order of a class is read once.

use super::bindings::children;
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

/// `typing.Generic` and `abc.ABC` define nothing that a `super()` call asks for, but for the two
/// hooks of `Generic`.
fn defines_little(entry: &Entry<'_>) -> bool {
    matches!(entry, Entry::Outside(module, name)
        if matches!((module.as_str(), name.as_str()), ("typing", "Generic") | ("abc", "ABC")))
}

impl Entry<'_> {
    /// Whether the lookup of `name` can go past this class from outside, which stands in `order`
    /// before the holder. `Protocol` cannot: it writes an `__init__` into its subclasses.
    pub(super) fn passes(&self, order: &[Entry<'_>], name: &str) -> bool {
        defines_little(self)
            && !matches!(name, "__init_subclass__" | "__class_getitem__")
            && order
                .iter()
                .all(|entry| matches!(entry, Entry::Class(_)) || defines_little(entry))
    }

    /// `typing.Generic`, or `Protocol`, which is below it.
    fn is_generic(&self) -> bool {
        matches!(self, Entry::Outside(module, name)
            if matches!(module.as_str(), "typing" | "typing_extensions")
                && matches!(name.as_str(), "Generic" | "Protocol"))
    }
}

/// One base of a class statement.
pub(super) struct Direct<'a> {
    pub(super) node: Node<'a>,
    /// What it stands for, when that is read.
    pub(super) read: Option<Entry<'a>>,
    /// Every class it may stand for.
    pub(super) classes: Vec<ClassKey<'a>>,
    subscripted: bool,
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
        let mut expression = Some(node);
        while let Some(inner) = expression.filter(|e| e.kind() == "parenthesized_expression") {
            expression = children(inner).next();
        }
        Self {
            node,
            read,
            classes: bases.classes.iter().copied().collect(),
            subscripted: expression.is_some_and(|e| e.kind() == "subscript"),
        }
    }
}

/// The method order of one class.
pub(super) struct Order<'a> {
    /// `None` when a base is unread or no order keeps them all.
    pub(super) entries: Option<Vec<Entry<'a>>>,
    /// The files of every class in it and above it, also when it could not be built.
    pub(super) files: BTreeSet<String>,
}

impl<'a> Subclasses<'a> {
    pub(super) fn order(&mut self, class: ClassKey<'a>) -> Rc<Order<'a>> {
        if let Some(order) = self.orders.get(&class) {
            return order.clone();
        }
        let files = self.files_above(class);
        // A class that stands above itself has no order.
        let cycle = Order {
            entries: None,
            files: files.clone(),
        };
        self.orders.insert(class, Rc::new(cycle));
        let entries = self.entries(class, &mut BTreeSet::new());
        let order = Rc::new(Order { entries, files });
        self.orders.insert(class, order.clone());
        order
    }

    fn entries(
        &mut self,
        class: ClassKey<'a>,
        files: &mut BTreeSet<String>,
    ) -> Option<Vec<Entry<'a>>> {
        let found = self.classes.get(&class)?;
        let name = found.node.child_by_field_name("name")?;
        let name = self.universe.modules[class.0].file.node_text(&name);
        // A write can put another object under the name.
        if found.node.has_error() || self.universe.writes.rebound(class.0, name) {
            return None;
        }
        let direct = found.direct.clone();
        let mut parents = Vec::new();
        for (at, base) in direct.iter().enumerate() {
            let entry = base.read.clone()?;
            match &entry {
                // Every class ends in `object`: before another base Python refuses it.
                Entry::Outside(module, name) if (&**module, &**name) == ("builtins", "object") => {
                    if at + 1 < direct.len() {
                        return None;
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
                Entry::Class(key) if base.subscripted && self.binds_class_getitem(*key, files) => {
                    return None;
                }
                _ => {}
            }
            parents.push(entry);
        }
        let sequences = parents
            .iter()
            .map(|parent| match parent {
                Entry::Class(key) => self.order(*key).entries.clone(),
                outside => Some(vec![outside.clone()]),
            })
            .collect::<Option<Vec<_>>>()?;
        merge(Entry::Class(class), sequences, parents)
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
                            matches!(entry, Entry::Outside(..))
                                && (entry.is_generic() || !defines_little(entry))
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
