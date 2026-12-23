function f() {
  let x = 2;
  for (;;) {
    if (c()) {
      x = 5;
      break;
    }
    if (b()) return;
  }
  sink(10, x);
}
