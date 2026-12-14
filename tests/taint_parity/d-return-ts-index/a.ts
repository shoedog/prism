function f(v: string) {
  return v[0];
}
function entry() {
  const y = acquire(); // @SRC
  const out = f(y);
  observe(out); // @SINK
}
