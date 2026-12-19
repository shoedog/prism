function f() {
  let x = 2;
  while (!0) {
    x = 4;
    if (b()) break;
  }
  sink(7, x);
}
