function f(v: string) {
  return v.toUpperCase();
}
function entry() {
  const y = acquire(); // @SRC
  const out = f(y);
  observe(out); // @SINK
}
