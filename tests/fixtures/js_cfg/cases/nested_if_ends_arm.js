function f(y) {
  let x = vx(1);
  if (c()) {
    x = vx(2);
    if (c()) {
      x = vx(3);
    }
  } else if (c()) {
    rx(4, x);
  }
}
