function f(y) {
  let x = vx(1);
  out: {
    if (c()) break out;
    x = vx(2);
  }
  rx(3, x);
}
