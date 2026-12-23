const f = (k) =>
  [c(), () => { var x = 2;
    x = 3;
    sink(4, x); }, c()];
