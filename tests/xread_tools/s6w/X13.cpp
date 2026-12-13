int f(int x) { return [&] { using x = int; int (h)(x); return 0; }(); }
