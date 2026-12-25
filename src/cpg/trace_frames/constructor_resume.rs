use super::{CodePropertyGraph, FramedRun, FramedState, NodeIndex, Relation, Stacks};
use crate::cpg::trace_feeds::WitnessHop;

impl FramedRun {
    /// A fallback-only witness has a crossing depth but no certified stack.
    /// Retain its complete prefix and frame any new descent from its endpoint.
    pub(in crate::cpg) fn open_replay_witness(
        &mut self,
        cpg: &CodePropertyGraph,
        root: NodeIndex,
        path: &[WitnessHop],
    ) {
        if path.last().is_none_or(|hop| hop.0 != root) {
            return;
        }
        let mut state = FramedState {
            node: root,
            depth: 0,
            stack: Stacks::UNKNOWN,
        };
        let mut previous = 0;
        for &(_, to, relation) in path.iter().rev() {
            state.node = to;
            state.depth += usize::from(matches!(
                relation,
                Relation::CallDescent | Relation::ReturnFlow
            ));
            previous = self.append_visit(cpg, &state, Some((previous, relation)));
        }
        self.best.insert(state.key(), previous);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ast::ParsedFile;
    use crate::cpg::{CpgNode, Relation};
    use crate::languages::Language;
    use std::collections::BTreeMap;

    #[test]
    fn constructor_resume_keeps_the_replay_prefix_and_its_depth() {
        let parsed = ParsedFile::parse(
            "app.py",
            "def relay(x):\n    return x\ndef run(t):\n    relay(t)\n",
            Language::Python,
        )
        .unwrap();
        let cpg = CodePropertyGraph::build(&BTreeMap::from([("app.py".into(), parsed)]));
        let at = |line| {
            cpg.nodes_at("app.py", line)
                .into_iter()
                .find(|&node| matches!(cpg.node(node), CpgNode::Variable { .. }))
                .unwrap()
        };
        let (root, actual, formal) = (at(3), at(4), at(1));
        let mut run = FramedRun::default();
        run.visit(
            &cpg,
            &FramedState {
                node: root,
                stack: Stacks::ROOT,
                depth: 0,
            },
            None,
        );
        run.open_replay_witness(&cpg, root, &[(actual, formal, Relation::CallDescent)]);
        assert_eq!(run.visits().len(), 1);
        run.open_replay_witness(
            &cpg,
            root,
            &[
                (actual, formal, Relation::CallDescent),
                (root, actual, Relation::DataFlow),
            ],
        );
        let visits = run.visits();
        assert_eq!((visits[2].pred, visits[2].crossings), (Some(1), 1));
        assert_eq!((visits[1].pred, visits[1].node), (Some(0), actual));
        assert_eq!(run.states().len(), 2);
        assert!(run.states().iter().any(|(state, _)| {
            state.node == formal && state.stack == Stacks::UNKNOWN && state.depth == 1
        }));
    }
}
