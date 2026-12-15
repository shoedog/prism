struct P2 { int a, b; };
int f(P2 pr) { auto [x, y] = pr; return [&] { int (n)(x); return n + y; }(); }
