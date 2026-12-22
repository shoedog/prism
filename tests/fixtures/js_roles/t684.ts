function t1(x: any) {
  log();
  let v: typeof x = 1;
}
function t2(x: any) {
  log();
  const v = ident<typeof x>(1);
}
function t3(x: any, y: any) {
  log();
  const v = y as typeof x;
  return v;
}
function t4(x: any, y: any) {
  log();
  const v = y satisfies typeof x;
  return v;
}
function t5(x: any) {
  log();
  type T = typeof x;
  interface I { f: typeof x }
}
function t6(x: any, y: any) {
  log();
  const v = <typeof x>y;
  return v;
}
function t7(x: any) {
  log();
  function inner(p: typeof x): typeof x { return p; }
  return inner;
}
function t8(x: any, y: any) {
  log();
  if (isT<typeof x>(y)) { log(); }
  const z: Array<typeof x> = [];
  let w: (typeof x)[] ;
}
function t9(x: any) {
  log();
  const v = x as number;
  const u = x!;
  return [v, u, x satisfies number];
}
function t10(x: any) {
  log();
  let v: x.Foo = 1;
  let w: keyof typeof x;
}
function t11(x: any) {
  log();
  const f = (a: typeof x) => a;
  class K<T extends typeof x> { m(p: typeof x) {} }
}
