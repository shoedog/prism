function f(v: string) {
  return v === 'fixed' ? v : 'fixed';
}
function entry() {
  const y = acquire(); // @SRC
  const out = f(y);
  observe(out); // @SINK
}
