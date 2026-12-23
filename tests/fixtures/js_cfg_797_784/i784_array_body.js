const outer = (k) =>
  [a(), () => { var t = src();
    t++;
    sink(t); }, b()];
