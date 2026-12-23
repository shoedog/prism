function f() {
  let x = 2;
  if (c()) {
    x = 4;
    while (true) {
      x = 6;
      if (b()) break;
    }
  } else if (c(9, x)) {
    sink(10, x);
  } else {
    sink(12, x);
  }
  sink(14, x);
}
