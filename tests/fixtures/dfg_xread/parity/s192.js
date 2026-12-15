function use(x) {}
function g(x) { return {}; }
function s192(o) {
  const n = o + 0, m = o + 1;
  use(n);
  use(m);
  use(o);
}
function s193(x, v) {
  g(x).a = v;
  g(x)[0] = v;
  use(x);
}
