function f(y) {
  let x = vx(1);
  const g = () => { x = vx(2); };
  if (c()) g();
  rx(3, x);
}
