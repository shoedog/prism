function f(v: string) {
  return v.slice(0, 0);
}
function entry() {
  const y = acquire(); // @SRC
  const out = f(y);
  observe(out); // @SINK
}
