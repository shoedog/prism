int f(int x) { return [&] { struct x {}; int (h)(x); return 0; }(); }
