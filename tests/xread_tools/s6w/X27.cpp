#define MK2(a, n) struct n { int a; }
int f(int x) { return [&] { MK2(q, x); int (h)(x); return 0; }(); }
