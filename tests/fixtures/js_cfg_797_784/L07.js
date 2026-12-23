function f() {
  let x = 2;
  while (true) {
    sink(4, x);
    x = 5;
    if (b()) return;
  }
  sink(8, x);
}
