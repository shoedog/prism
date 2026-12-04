async function f(p) {
  const v = p;
  return await v;
}
async function entry() {
  const y = acquire(); // @SRC
  const out = f(y);
  observe(await out); // @SINK
}
