//! Python's method order (C3) over several bases.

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
