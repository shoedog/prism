struct Q { operator int() const { return 1; } };
int f(Q x) { return [&] { int (n)(x); return n; }(); }
