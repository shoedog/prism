function f() {
  let x = 2;
  while (true) {
    x = 4;
    if (b()) break;
  }
  sink(7, x);
}
