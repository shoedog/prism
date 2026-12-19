function ga1(x) {
  x = 5;
  log();
  x = arguments[0].x;
  return 0;
}
function gs1(x) {
  "use strict";
  x = 5;
  log();
  x = arguments[0].x;
  return 0;
}
function ge1(x, s) {
  x = 5;
  log();
  x = eval(s).x;
  return 0;
}
function d1(c, o) {
  var text = c;
  log();
  var text = o.text;
  return text;
}
function nested1(c, o) {
  var text = c;
  log();
  text = o.text; run(() => text);
  return 0;
}
