function f() {
  let x = 2;
  if (c()) {
    x = 4;
    while (true) {
      x = 6;
      if (b()) break;
    }
  } else {
    sink(10, x);
  }
  sink(12, x);
}
