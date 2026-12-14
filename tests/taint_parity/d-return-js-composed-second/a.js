function f(v) {
  return ("a" + v).slice(0, 1) + v; // @SRC
}
function entry() {
  const y = acquire();
  const out = f(y);
  observe(out); // @SINK
}
