//! The persisted element-recall ledger (lane 10, I2, DESIGN section 5) and its public projection.
//!
//! One [`ElementLedger`] per file lives in `RdFileStats`; the repository-wide counters are the
//! fold of the files' ledgers ([`ElementLedger::merge`]: maximum for `max_candidates`, sums for the
//! rest) and are recomputed from `rd_function_stats()` at every build, so a cache hit and a partial
//! hit agree with a cold build. The public names are `dfg_element_recall_` plus [`NAMES`]; JSON
//! readers see them flat, beside the other `dfg_*` counters, and omitted when every one is zero.
use super::super::py_weaken as weaken;
use super::limits::RdExit;
use super::preview::OwnerPreview;
use crate::cpg::DfgLabelStats;
use crate::data_flow::DataFlowGraph;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// The nine suffixes, in the order of DESIGN section 5's table.
pub(crate) const NAMES: [&str; 9] = [
    "candidates",
    "max_candidates",
    "functions_capped",
    "candidates_capped",
    "reads_over_fanin",
    "functions_over_edge_cap",
    "edges",
    "functions_over_rd_cap",
    "functions_without_cfg",
];

const PREFIX: &str = "dfg_element_recall_";

/// Element-recall counters of a file (or, folded, of a repository). Units are in the design's
/// table: `candidates` is the raw work `P` of the available owners, capped ones included.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ElementLedger {
    pub candidates: u64,
    pub max_candidates: u64,
    pub functions_capped: u64,
    pub candidates_capped: u64,
    pub reads_over_fanin: u64,
    pub functions_over_edge_cap: u64,
    pub edges: u64,
    pub functions_over_rd_cap: u64,
    pub functions_without_cfg: u64,
}

impl ElementLedger {
    fn values(&self) -> [u64; 9] {
        [
            self.candidates,
            self.max_candidates,
            self.functions_capped,
            self.candidates_capped,
            self.reads_over_fanin,
            self.functions_over_edge_cap,
            self.edges,
            self.functions_over_rd_cap,
            self.functions_without_cfg,
        ]
    }

    pub fn is_zero(&self) -> bool {
        self.values().iter().all(|n| *n == 0)
    }

    /// Fold another ledger in: `max_candidates` by maximum, every other counter by sum.
    pub(crate) fn merge(&mut self, other: &Self) {
        let sum = |a: u64, b: u64| a.saturating_add(b);
        self.candidates = sum(self.candidates, other.candidates);
        self.max_candidates = self.max_candidates.max(other.max_candidates);
        self.functions_capped = sum(self.functions_capped, other.functions_capped);
        self.candidates_capped = sum(self.candidates_capped, other.candidates_capped);
        self.reads_over_fanin = sum(self.reads_over_fanin, other.reads_over_fanin);
        self.functions_over_edge_cap =
            sum(self.functions_over_edge_cap, other.functions_over_edge_cap);
        self.edges = sum(self.edges, other.edges);
        self.functions_over_rd_cap = sum(self.functions_over_rd_cap, other.functions_over_rd_cap);
        self.functions_without_cfg = sum(self.functions_without_cfg, other.functions_without_cfg);
    }

    /// Account one owner's preview (`edges` are counted where they are published). An owner with
    /// no admitted `(W, R)` pair contributes nothing; an RD-unavailable one is counted once for
    /// its reason (`P` is unknown for it).
    pub(crate) fn record_owner(&mut self, pv: &OwnerPreview) {
        if pv.attrition.admitted == 0 {
            return;
        }
        let one = |n: &mut u64| *n += 1;
        match pv.rd.exit {
            RdExit::DefCap | RdExit::LineCap => one(&mut self.functions_over_rd_cap),
            RdExit::NoCfg => one(&mut self.functions_without_cfg),
            RdExit::Unseen => {}
            RdExit::Available => {
                let p = pv.work.map_or(0, |w| w.total);
                self.candidates = self.candidates.saturating_add(p);
                self.max_candidates = self.max_candidates.max(p);
                if pv.raw_capped {
                    one(&mut self.functions_capped);
                    self.candidates_capped = self.candidates_capped.saturating_add(p);
                }
                self.reads_over_fanin += pv.fanin_reads as u64;
                self.functions_over_edge_cap += u64::from(pv.over_edge_cap);
            }
        }
    }

    /// Take the flat keys out of a JSON stats object.
    pub(crate) fn gather(stats: &mut Map<String, Value>) -> Self {
        let mut at = |name: &str| {
            let n = stats.remove(&format!("{PREFIX}{name}"));
            n.and_then(|n| n.as_u64()).unwrap_or(0)
        };
        let v = NAMES.map(&mut at);
        ElementLedger {
            candidates: v[0],
            max_candidates: v[1],
            functions_capped: v[2],
            candidates_capped: v[3],
            reads_over_fanin: v[4],
            functions_over_edge_cap: v[5],
            edges: v[6],
            functions_over_rd_cap: v[7],
            functions_without_cfg: v[8],
        }
    }
}

impl DfgLabelStats {
    /// Recompute the repository counters from the files' persisted ledgers.
    pub(crate) fn record_element_stats(&mut self, dfg: &DataFlowGraph) {
        let mut total = ElementLedger::default();
        for stats in dfg.rd_function_stats().values() {
            total.merge(&stats.element_recall);
        }
        self.dfg_element_recall = total;
    }
}

/// A JSON object read as its pairs in document order (a `Map` would sort the keys).
struct OrderedPairs(Vec<(String, Value)>);

impl<'de> Deserialize<'de> for OrderedPairs {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> serde::de::Visitor<'de> for V {
            type Value = OrderedPairs;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("an object")
            }
            fn visit_map<A: serde::de::MapAccess<'de>>(
                self,
                mut m: A,
            ) -> Result<Self::Value, A::Error> {
                let mut pairs = Vec::new();
                while let Some(pair) = m.next_entry::<String, Value>()? {
                    pairs.push(pair);
                }
                Ok(OrderedPairs(pairs))
            }
        }
        d.deserialize_map(V)
    }
}

/// The JSON form of the stats: the derived layout, in declaration order, with the element ledger
/// lifted to flat keys appended after the last field, or omitted when zero (so a repository with no
/// published element edge prints the bytes it always did). Binary formats keep the derived
/// (positional) layout.
impl Serialize for DfgLabelStats {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        if !s.is_human_readable() {
            return DfgLabelStats::serialize(self, s);
        }
        let mut text = Vec::new();
        DfgLabelStats::serialize(self, &mut serde_json::Serializer::new(&mut text))
            .map_err(serde::ser::Error::custom)?;
        let OrderedPairs(mut pairs) =
            serde_json::from_slice(&text).map_err(serde::ser::Error::custom)?;
        pairs.retain(|(k, _)| k != "dfg_element_recall" && k != "dfg_py_weaken");
        if !self.dfg_element_recall.is_zero() {
            for (name, n) in NAMES.iter().zip(self.dfg_element_recall.values()) {
                pairs.push((format!("{PREFIX}{name}"), n.into()));
            }
        }
        if !self.dfg_py_weaken.is_zero() {
            for (name, n) in weaken::NAMES.iter().zip(self.dfg_py_weaken.values()) {
                pairs.push((format!("{}{name}", weaken::PREFIX), n.into()));
            }
        }
        s.collect_map(pairs)
    }
}

impl<'de> Deserialize<'de> for DfgLabelStats {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        if !d.is_human_readable() {
            return DfgLabelStats::deserialize(d);
        }
        let Value::Object(mut map) = Value::deserialize(d)? else {
            return Err(serde::de::Error::custom("DfgLabelStats is an object"));
        };
        let ledger = ElementLedger::gather(&mut map);
        map.insert(
            "dfg_element_recall".into(),
            serde_json::to_value(ledger).map_err(serde::de::Error::custom)?,
        );
        let weakened = weaken::PyWeakenLedger::gather(&mut map);
        map.insert(
            "dfg_py_weaken".into(),
            serde_json::to_value(weakened).map_err(serde::de::Error::custom)?,
        );
        DfgLabelStats::deserialize(Value::Object(map)).map_err(serde::de::Error::custom)
    }
}

/// The JSON form of a file's stats omits a zero `element_recall` and a zero `py_weaken`, so the
/// serialized views of every file without a published element edge or a weakened label keep their
/// shape; binary formats keep the derived layout.
impl Serialize for crate::cpg::RdFileStats {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        if !s.is_human_readable() || !self.element_recall.is_zero() && !self.py_weaken.is_zero() {
            return crate::cpg::RdFileStats::serialize(self, s);
        }
        let plain = crate::cpg::RdFileStats::serialize(self, serde_json::value::Serializer);
        let Value::Object(mut map) = plain.map_err(serde::ser::Error::custom)? else {
            return Err(serde::ser::Error::custom("RdFileStats is an object"));
        };
        if self.element_recall.is_zero() {
            map.remove("element_recall");
        }
        if self.py_weaken.is_zero() {
            map.remove("py_weaken");
        }
        Value::Object(map).serialize(s)
    }
}

impl<'de> Deserialize<'de> for crate::cpg::RdFileStats {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        if !d.is_human_readable() {
            return crate::cpg::RdFileStats::deserialize(d);
        }
        let Value::Object(mut map) = Value::deserialize(d)? else {
            return Err(serde::de::Error::custom("RdFileStats is an object"));
        };
        let zero =
            serde_json::to_value(ElementLedger::default()).map_err(serde::de::Error::custom)?;
        map.entry("element_recall").or_insert(zero);
        let zero = serde_json::to_value(weaken::PyWeakenLedger::default())
            .map_err(serde::de::Error::custom)?;
        map.entry("py_weaken").or_insert(zero);
        crate::cpg::RdFileStats::deserialize(Value::Object(map)).map_err(serde::de::Error::custom)
    }
}
