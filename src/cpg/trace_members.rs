//! The member tags of the framed walk's states (slice K1): the interner, the cap and the hops
//! the tags cut. What a hop does to a tag is decided in `walk_proofs/member.rs`.
//!
//! A state's tag is part of its key. A node holds at most [`TAG_CAP`] tags per root; one more
//! arrives as the whole value, so the cap widens and never cuts. When the root falls back to the
//! node-keyed replay (no tags there), a hop stays cut only if every state of its source cut it.

use std::collections::{BTreeMap, BTreeSet};

use petgraph::graph::NodeIndex;

use super::trace_frames::FrameKey;
use super::trace_walk::TagStep;
use super::walk_proofs::member::{member_step, note_external, Keys, MemberCache, MemberStep};
use super::{CodePropertyGraph, Relation, SameLineOrderView};

/// An interned member tag; [`TagId::WHOLE`] is no tag (the whole value).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct TagId(u32);

impl TagId {
    pub(super) const WHOLE: TagId = TagId(0);
}

/// Distinct tags one node may hold in one root's walk.
pub(super) const TAG_CAP: usize = 8;

#[derive(Default)]
pub(super) struct MemberTags {
    keys: Vec<Keys>, // id - 1 -> keys
    ids: BTreeMap<Keys, TagId>,
    at: BTreeMap<NodeIndex, BTreeSet<TagId>>,
    cut: BTreeSet<(NodeIndex, NodeIndex, TagId)>,
}

impl MemberTags {
    fn get(&self, id: TagId) -> Option<&Keys> {
        self.keys.get((id.0 as usize).checked_sub(1)?)
    }

    fn intern(&mut self, keys: Keys) -> TagId {
        let Self { keys: all, ids, .. } = self;
        *ids.entry(keys.clone()).or_insert_with(|| {
            all.push(keys);
            TagId(all.len() as u32)
        })
    }

    /// The tag `keys` as held at `node`: the whole value past the cap.
    pub(super) fn admit(&mut self, node: NodeIndex, keys: Keys) -> TagId {
        let id = self.intern(keys);
        let held = self.at.entry(node).or_default();
        if held.contains(&id) || held.len() < TAG_CAP {
            held.insert(id);
            id
        } else {
            TagId::WHOLE
        }
    }

    /// A state tagged `tag` cut `hop`.
    pub(super) fn note_cut(&mut self, (from, to): (NodeIndex, NodeIndex), tag: TagId) {
        self.cut.insert((from, to, tag));
    }

    /// The tag after the admitted hop out of a state tagged `tag` (`crossing`: the relation of a
    /// crossing hop), or the cut. Without the parsed files nothing is tagged.
    pub(super) fn step(
        &mut self,
        tag: TagId,
        cpg: &CodePropertyGraph,
        view: Option<&dyn SameLineOrderView>,
        cache: &mut MemberCache,
        hop: (NodeIndex, NodeIndex),
        crossing: Option<Relation>,
    ) -> TagStep {
        let whole = TagStep::Next(TagId::WHOLE);
        let descent = crossing == Some(Relation::CallDescent);
        let Some(view) = view.filter(|_| crossing.is_none() || descent) else {
            return whole;
        };
        match member_step(cpg, view, cache, self.get(tag), hop, descent) {
            MemberStep::Cut { external } => {
                if external {
                    note_external();
                }
                self.note_cut(hop, tag);
                TagStep::Cut
            }
            MemberStep::Next(None) => whole,
            MemberStep::Next(Some(keys)) => TagStep::Next(self.admit(hop.1, keys)),
        }
    }

    /// The hops cut out of every state the walk kept (`states`) at their source node.
    pub(super) fn unanimous<'a>(
        &self,
        states: impl Iterator<Item = &'a FrameKey>,
    ) -> BTreeSet<(NodeIndex, NodeIndex)> {
        let mut tags: BTreeMap<NodeIndex, BTreeSet<TagId>> = BTreeMap::new();
        for &(node, _, _, tag) in states {
            tags.entry(node).or_default().insert(tag);
        }
        self.cut
            .iter()
            .filter(|(from, to, _)| {
                tags.get(from).is_some_and(|held| {
                    held.iter()
                        .all(|tag| self.cut.contains(&(*from, *to, *tag)))
                })
            })
            .map(|&(from, to, _)| (from, to))
            .collect()
    }
}
