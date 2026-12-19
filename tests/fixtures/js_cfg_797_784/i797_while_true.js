function g() {
  let x = 0;
  while (true) {
    x = 1;
    if (c()) break;
  }
  sink(x);
}
