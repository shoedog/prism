function f() {
  let x = 2;
  while (1) {
    x = 4;
    if (b()) break;
  }
  sink(7, x);
}
