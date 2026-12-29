//! Persisted owner identities for the independent Go recall lane.
use super::FallbackFunctionKey;
use crate::access_path::AccessPath;
use crate::cpg::FlowConfidence;
use crate::data_flow::VarLocation;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::collections::BTreeMap;

/// Byte identity of one admitted receiver edge inside its file.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub(crate) struct ReceiverKey {
    pub from_start: usize,
    pub from_end: usize,
    pub from_path: AccessPath,
    pub to_start: usize,
    pub to_end: usize,
}

/// A receiver recall edge `Def(p.f) -> Use(R)` of `R.M(..)`, recorded with its
/// selector `M` so the repository-wide pass can refuse it when `M` is a
/// func-typed field of the package (a field read, not a receiver). The edge
/// is present in the graph unless `refused` holds its endpoints.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ReceiverEdge {
    pub selector: String,
    pub label: FlowConfidence,
    /// The receiver Use exists only as this lane's endpoint.
    pub new_use: bool,
    /// Endpoints of an edge currently removed from the graph.
    pub refused: Option<(VarLocation, VarLocation)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub(crate) enum Status {
    Admitted(usize),
    DefinitionsOrStatementsCap,
    NoCfg,
    AdditionCap(usize),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RecallStats(
    BTreeMap<FallbackFunctionKey, Status>,
    BTreeMap<ReceiverKey, ReceiverEdge>,
    /// Stores into containers (`go_element_store`), apart from the owner's field status: what
    /// became of them, and the edges left out because their read is not alone on its line.
    BTreeMap<FallbackFunctionKey, (Status, usize)>,
);

impl Serialize for RecallStats {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeTuple;
        struct Rows<'a, K, V>(&'a BTreeMap<K, V>);
        impl<K: Serialize, V: Serialize> Serialize for Rows<'_, K, V> {
            fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
                s.collect_seq(self.0)
            }
        }
        let mut t = s.serialize_tuple(3)?;
        t.serialize_element(&Rows(&self.0))?;
        t.serialize_element(&Rows(&self.1))?;
        t.serialize_element(&Rows(&self.2))?;
        t.end()
    }
}
impl<'de> Deserialize<'de> for RecallStats {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let (rows, receivers, elements) = <(
            Vec<(FallbackFunctionKey, Status)>,
            Vec<(ReceiverKey, ReceiverEdge)>,
            Vec<(FallbackFunctionKey, (Status, usize))>,
        )>::deserialize(d)?;
        if rows.windows(2).any(|w| w[0].0 >= w[1].0)
            || receivers.windows(2).any(|w| w[0].0 >= w[1].0)
            || elements.windows(2).any(|w| w[0].0 >= w[1].0)
        {
            return Err(serde::de::Error::custom("DFG recall map order/duplicate"));
        }
        let count = |status: &Status| match status {
            Status::Admitted(n) | Status::AdditionCap(n) => *n,
            _ => 0,
        };
        let total =
            |counts: Vec<usize>| counts.iter().try_fold(0usize, |sum, n| sum.checked_add(*n));
        let (joined, refused) = elements.iter().map(|(_, (s, n))| (count(s), *n)).unzip();
        for counts in [rows.iter().map(|r| count(&r.1)).collect(), joined, refused] {
            total(counts).ok_or_else(|| serde::de::Error::custom("DFG recall count overflow"))?;
        }
        Ok(Self(
            rows.into_iter().collect(),
            receivers.into_iter().collect(),
            elements.into_iter().collect(),
        ))
    }
}
impl RecallStats {
    pub(crate) fn record(&mut self, key: FallbackFunctionKey, status: Status) {
        self.0
            .entry(key)
            .and_modify(|old| *old = (*old).max(status))
            .or_insert(status);
    }
    pub(crate) fn merge(&mut self, other: Self) {
        for (key, status) in other.0 {
            self.record(key, status);
        }
        self.1.extend(other.1);
        for (key, (status, refused)) in other.2 {
            self.record_elements(key, status, refused);
        }
    }
    pub(crate) fn record_elements(
        &mut self,
        key: FallbackFunctionKey,
        status: Status,
        refused: usize,
    ) {
        self.2
            .entry(key)
            .and_modify(|old| *old = (*old).max((status, refused)))
            .or_insert((status, refused));
    }
    /// Edges from a store into a container to a read of the whole container.
    pub fn elements(&self) -> usize {
        self.2
            .values()
            .map(|(status, _)| match status {
                Status::Admitted(n) => *n,
                _ => 0,
            })
            .sum()
    }
    /// Such edges left out because the graph has no Use of the read that is alone on its line. A read
    /// that the syntax refuses before (`f(m, m)`) is no candidate and is not counted.
    pub fn elements_refused(&self) -> usize {
        self.2.values().map(|(_, refused)| refused).sum()
    }
    /// Such edges left out because the owner has too many of them.
    pub fn elements_capped(&self) -> usize {
        self.2
            .values()
            .map(|(status, _)| match status {
                Status::AdditionCap(n) => *n,
                _ => 0,
            })
            .sum()
    }
    /// Owners with such stores that have no usable control flow, or are over the RD limits.
    pub fn elements_skipped(&self) -> usize {
        self.2
            .values()
            .filter(|(s, _)| matches!(s, Status::NoCfg | Status::DefinitionsOrStatementsCap))
            .count()
    }
    pub(crate) fn record_receiver(&mut self, key: ReceiverKey, edge: ReceiverEdge) {
        self.1.entry(key).or_insert(edge);
    }
    pub(crate) fn receivers(&self) -> &BTreeMap<ReceiverKey, ReceiverEdge> {
        &self.1
    }
    pub(crate) fn receivers_mut(&mut self) -> &mut BTreeMap<ReceiverKey, ReceiverEdge> {
        &mut self.1
    }
    /// Receiver edges currently removed because the selector is a func-typed
    /// field of the package.
    pub fn receivers_refused(&self) -> usize {
        self.1.values().filter(|e| e.refused.is_some()).count()
    }
    pub fn functions_over_cap(&self) -> usize {
        self.0
            .values()
            .filter(|s| matches!(s, Status::DefinitionsOrStatementsCap))
            .count()
    }
    pub fn functions_without_cfg(&self) -> usize {
        self.0
            .values()
            .filter(|s| matches!(s, Status::NoCfg))
            .count()
    }
    pub fn functions_capped(&self) -> usize {
        self.0
            .values()
            .filter(|s| matches!(s, Status::AdditionCap(_)))
            .count()
    }
    pub fn candidates_capped(&self) -> usize {
        self.0
            .values()
            .filter_map(|s| match s {
                Status::AdditionCap(n) => Some(n),
                _ => None,
            })
            .sum()
    }
    pub fn candidates(&self) -> usize {
        self.0
            .values()
            .filter_map(|s| match s {
                Status::AdditionCap(n) | Status::Admitted(n) => Some(n),
                _ => None,
            })
            .sum()
    }
    pub fn max_candidates(&self) -> usize {
        self.0
            .values()
            .filter_map(|s| match s {
                Status::AdditionCap(n) | Status::Admitted(n) => Some(*n),
                _ => None,
            })
            .max()
            .unwrap_or(0)
    }
}
