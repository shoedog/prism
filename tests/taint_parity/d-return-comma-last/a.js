function fixed(z) { return 'fixed'; }
function f(p) {
  const v = p;
  return ('fixed', v);
}
function entry() {
  const y = acquire(); // @SRC
  const out = f(y);
  observe(out); // @SINK
}
