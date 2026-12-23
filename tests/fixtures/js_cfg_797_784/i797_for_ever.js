function g() {
  let x = 0;
  for (;;) {
    x = 1;
    if (c()) break;
  }
  sink(x);
}
