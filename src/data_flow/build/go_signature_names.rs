//! Seam only: the rule of #1310 is not written yet.
#[cfg(test)]
pub(super) fn with_rule_disabled<T>(f: impl FnOnce() -> T) -> T {
    f()
}
