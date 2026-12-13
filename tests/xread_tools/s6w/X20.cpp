int f(int x) { int t = 0; t += sizeof([&] { int (n)(x); return n; }()); return t; }
