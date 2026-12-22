//! The S4W ledger: per-file counts of the label keys the pass moved, by class (K1 only).

/// Per-file counts of label keys the pass changed. S4W keeps class K1 alone (controller ruling
/// after the 2026-12-22 blind read); W1, W5 and K2 are left to S4.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct PyWeakenLedger {
    pub k1: u64,
}

/// The JSON suffixes of `dfg_py_weaken_*`, in field order.
pub(crate) const NAMES: [&str; 1] = ["k1"];
pub(crate) const PREFIX: &str = "dfg_py_weaken_";

impl PyWeakenLedger {
    pub(crate) fn values(&self) -> [u64; 1] {
        [self.k1]
    }

    pub fn is_zero(&self) -> bool {
        self.values().iter().all(|n| *n == 0)
    }

    pub(crate) fn merge(&mut self, other: &Self) {
        self.k1 = self.k1.saturating_add(other.k1);
    }

    /// Take the flat `dfg_py_weaken_*` keys out of a JSON stats object.
    pub(crate) fn gather(stats: &mut serde_json::Map<String, serde_json::Value>) -> Self {
        let mut at = |name: &str| {
            let n = stats.remove(&format!("{PREFIX}{name}"));
            n.and_then(|n| n.as_u64()).unwrap_or(0)
        };
        let [k1] = NAMES.map(&mut at);
        PyWeakenLedger { k1 }
    }

    pub(super) fn bump(&mut self, class: Class) {
        let n = match class {
            Class::K1 => &mut self.k1,
        };
        *n += 1;
    }
}

impl crate::cpg::DfgLabelStats {
    /// Sum the files' persisted ledgers (so cache hits agree with a cold build).
    pub(crate) fn record_py_weaken(&mut self, dfg: &crate::data_flow::DataFlowGraph) {
        let mut total = PyWeakenLedger::default();
        for stats in dfg.rd_function_stats().values() {
            total.merge(&stats.py_weaken);
        }
        self.dfg_py_weaken = total;
    }
}

/// The classes the pass moves (the trace's class column).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Class {
    K1,
}

impl Class {
    pub(super) fn name(self) -> &'static str {
        match self {
            Class::K1 => "K1",
        }
    }
}
