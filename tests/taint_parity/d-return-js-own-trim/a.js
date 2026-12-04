class Fixed { trim() { return 'fixed'; } }
function f(v) {
  return v.trim();
}
function entry() {
  const y = new Fixed(); // @SRC
  const out = f(y);
  observe(out); // @SINK
}
