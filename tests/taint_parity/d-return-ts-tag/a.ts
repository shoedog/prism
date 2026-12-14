function fixedTag(strings: TemplateStringsArray, ...xs: unknown[]) { return "fixed"; }
function f(v: string) {
  return fixedTag`ls ${v}`;
}
function entry() {
  const y = acquire(); // @SRC
  const out = f(y);
  observe(out); // @SINK
}
