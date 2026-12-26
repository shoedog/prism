function f(y) {
  let x = vx(1);
  try {
    G().v;
  } catch {
    x = vx(2);
  }
  rx(3, x);
}
