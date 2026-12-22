export function c1(c: any) {
  let X = c;
  log();
  class C extends X {}
  return C;
}
export function c2(c: any) {
  let X = c;
  log();
  class C { [X]() {} }
  return C;
}
export function c3(c: any) {
  let X = c;
  log();
  class C { field = X; }
  return C;
}
export function c4(c: any) {
  let X = c;
  log();
  class C { get x() { return X; } }
  return C;
}
export function c5(c: any) {
  let X = c;
  log();
  @X class C {}
  return C;
}
export function c6(c: any) {
  let x = c;
  log();
  enum E { A = x }
  return E;
}
export function c7(c: any) {
  let X = c;
  log();
  class C { X() {} }
  return C;
}
export function lm(dec: any, c: any) {
  let X = c;
  log();
  class Y { @dec m(arg: X.Foo) {} }
  return [X, Y];
}
export function lu(c: any) {
  let X = c;
  log();
  class Z { m(arg: X.Foo) {} }
  return [X, Z];
}
export function im(c: any) {
  let meta = c;
  log();
  sink(import.meta);
  return 0;
}
const mx = 1;
export { mx as my };
export { mx as mz } from "./m";
import { mx as mw } from "./m";
namespace N { export const a = mx; }
export function lp(dec: any, c: any) {
  let X = c;
  log();
  class W { @dec get m() { return 0 } set m(v: X.Foo) {} }
  return [X, W];
}
export function lq(dec: any, c: any) {
  let X = c;
  log();
  class V { get m(): X.Foo { return null as any } @dec set m(v: any) {} }
  return [X, V];
}
export function lr(c: any) {
  let X = c;
  log();
  class U { get m(): X.Foo { return null as any } set m(v: any) {} }
  return [X, U];
}
