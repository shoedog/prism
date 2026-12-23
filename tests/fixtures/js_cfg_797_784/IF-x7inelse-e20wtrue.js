function f() {
  let x = 2;
  if (c()) {
    sink(4, x);
  } else {
    x = 6;
    while (true) {
      x = 8;
      if (b()) break;
    }
  }
  sink(12, x);
}
