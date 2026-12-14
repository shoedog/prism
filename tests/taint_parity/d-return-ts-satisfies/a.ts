function f(v: string) {
  return v satisfies string;
}
function entry() {
  const y = acquire(); // @SRC
  const out = f(y);
  observe(out); // @SINK
}
