function f(y) {
  let x = vx(1);
  x ??= vx(2);
  x ||= vx(3);
  x &&= vx(4);
  rx(5, x);
}
