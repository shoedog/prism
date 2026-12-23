function f() {
  let x = 2;
  if (c()) {
    if (c()) {
      x = 5;
    while (true) {
      x = 7;
      if (b()) break;
    }
    } else {
      sink(11, x);
    }
  } else {
    sink(14, x);
  }
  sink(16, x);
}
