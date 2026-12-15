int f(int o, int x) { int t = [&] { return o; }(); t += [&] { int (n)(x); return n; }(); return t; }
