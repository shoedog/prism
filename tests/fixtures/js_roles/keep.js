function o1(c) {
  let x = c;
  log();
  x = x;
  return x;
}
function o2(c) {
  let x = c;
  log();
  [x = x] = [];
  return x;
}
function o3(c, obj) {
  let x = c;
  log();
  ({ [x]: x } = obj);
  return x;
}
function o4(c) {
  let x = c;
  log();
  for (x of x) { log(); }
  return x;
}
function o5(c) {
  let x = c;
  log();
  sink({ x });
  return 0;
}
function o6(c, obj, rhs) {
  let x = c;
  log();
  sink((obj[x] = rhs));
  return 0;
}
function o7(c) {
  let x = c;
  log();
  x += 1;
  return 0;
}
function o8(c) {
  let x = c;
  log();
  x++;
  return 0;
}
function o9(c) {
  let x = c;
  log();
  x`v=${x}`;
  return 0;
}
function o10(c, k) {
  let x = c;
  log();
  x?.[k];
  return 0;
}
function o11(c) {
  let x = c;
  log();
  sink(typeof x);
  return 0;
}
function o12(c) {
  let x = c;
  log();
  delete x;
  return 0;
}
function r4(c) {
  let x = c;
  log();
  function put() { x = 0; } function get() { return x; } get();
  return 0;
}
function e4(flag, c) {
  let x = c;
  log();
  use(flag && (x = 1), x);
  return 0;
}
function g5() { return 2; }
function e5(c) {
  let x = c;
  log();
  const y = g5((x = 1));
  return y;
}
function ga(x) {
  x = 5;
  log();
  return (x = arguments[0]);
}
function gs(x) {
  "use strict";
  x = 5;
  log();
  return (x = arguments[0]);
}
function ge(x, s) {
  x = 5;
  log();
  return (x = eval(s));
}
function gx(c) {
  let x = c;
  log();
  sink(\u0078); x = 1;
  return 0;
}
function un(c) {
  var undefined = c;
  log();
  return { undefined: undefined };
}
function lb(c) {
  let x = c;
  log();
  x: for (;;) { break x; }
  return 0;
}
function nt(c) {
  let target = c;
  log();
  sink(new.target);
  return 0;
}
function mp(x) {
  x.p = 7;
  return { x: (
    x
  ).p };
}
function e5b(c) {
  let x = c;
  log();
  const y = g5(x);
  return y;
}
class Ts {
  m(c) {
    this.v = c;
    log();
    return this.v;
  }
  n(c) {
    super.v = c;
    log();
    return super.v;
  }
}
