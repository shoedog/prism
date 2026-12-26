function f(y) {
  let x = vx(1);
  const g = () => rx(2, x);
  g();
  rx(3, x);
}
