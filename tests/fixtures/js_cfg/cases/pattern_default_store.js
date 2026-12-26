function f(y) {
  let x = vx(1);
  const { a = (x = vx(2)) } = Q();
  rx(3, x);
}
