function fixed(z: string) { return 'fixed'; }
function f(v: string) {
  return v + fixed(v);
}
function entry() {
  const y = acquire(); // @SRC
  const out = f(y);
  observe(out); // @SINK
}
