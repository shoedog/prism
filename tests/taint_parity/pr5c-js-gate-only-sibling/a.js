function id(v) {
  return v;
}
function entry() {
  const req = acquire(); // @SRC
  id(req.args.get('a'));
  const safe = id('fixed');
  observe(safe); // @SINK
}
