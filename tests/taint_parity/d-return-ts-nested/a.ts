function f(v: string) {
  return 'ls ' + (v + v);
}
function entry() {
  const y = acquire(); // @SRC
  const out = f(y);
  observe(out); // @SINK
}
