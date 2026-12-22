//! The S4W ledger: per-file counts of the label keys the pass moved, by class.

/// Per-file counts of label keys the pass changed, one class per key (attribution W1, W5, K1, K2).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct PyWeakenLedger {
    pub w1: u64,
    pub w5: u64,
    pub k1: u64,
    pub k2: u64,
}

/// The JSON suffixes of `dfg_py_weaken_*`, in field order.
pub(crate) const NAMES: [&str; 4] = ["w1", "w5", "k1", "k2"];
pub(crate) const PREFIX: &str = "dfg_py_weaken_";

impl PyWeakenLedger {
    pub(crate) fn values(&self) -> [u64; 4] {
        [self.w1, self.w5, self.k1, self.k2]
    }

    pub fn is_zero(&self) -> bool {
        self.values().iter().all(|n| *n == 0)
    }

    pub(crate) fn merge(&mut self, other: &Self) {
        self.w1 = self.w1.saturating_add(other.w1);
        self.w5 = self.w5.saturating_add(other.w5);
        self.k1 = self.k1.saturating_add(other.k1);
        self.k2 = self.k2.saturating_add(other.k2);
    }

    /// Take the flat `dfg_py_weaken_*` keys out of a JSON stats object.
    pub(crate) fn gather(stats: &mut serde_json::Map<String, serde_json::Value>) -> Self {
        let mut at = |name: &str| {
            let n = stats.remove(&format!("{PREFIX}{name}"));
            n.and_then(|n| n.as_u64()).unwrap_or(0)
        };
        let [w1, w5, k1, k2] = NAMES.map(&mut at);
        PyWeakenLedger { w1, w5, k1, k2 }
    }

    pub(super) fn bump(&mut self, class: Class) {
        let n = match class {
            Class::W1 => &mut self.w1,
            Class::W5 => &mut self.w5,
            Class::K1 => &mut self.k1,
            Class::K2 => &mut self.k2,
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

/// The classes in attribution order (section 2.5): the first that matches a key takes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Class {
    W1,
    W5,
    K1,
    K2,
}

impl Class {
    pub(super) fn name(self) -> &'static str {
        match self {
            Class::W1 => "W1",
            Class::W5 => "W5",
            Class::K1 => "K1",
            Class::K2 => "K2",
        }
    }
}
