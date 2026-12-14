function fixed(z) { return 'fixed'; }
function f(p) {
  const v = p;
  return <span>{v}</span>;
}
function entry() {
  const y = acquire(); // @SRC
  const out = f(y);
  observe(out); // @SINK
}
