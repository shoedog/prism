function f() {
  let x = 2;
  for (;;) {
    x = 4;
    if (b()) break;
  }
  sink(7, x);
}
