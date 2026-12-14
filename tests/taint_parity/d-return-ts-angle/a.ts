function f(v: string) {
  return <string>v;
}
function entry() {
  const y = acquire(); // @SRC
  const out = f(y);
  observe(out); // @SINK
}
