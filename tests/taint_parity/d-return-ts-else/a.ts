function f(v: string) {
  return false ? 'fixed' : v;
}
function entry() {
  const y = acquire(); // @SRC
  const out = f(y);
  observe(out); // @SINK
}
