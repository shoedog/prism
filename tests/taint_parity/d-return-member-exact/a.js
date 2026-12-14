function f(p) {
  const v = p;
  return v.cmd; // @SRC
}
function entry() {
  const y = acquire();
  const out = f(y);
  observe(out); // @SINK
}
