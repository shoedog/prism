struct x {};
int f(int o) { return [&](x) { int (h)(x); return 0; }(x{}) + o; }
