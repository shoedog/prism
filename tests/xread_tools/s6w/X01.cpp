#include "widen_types.h"
int f(int bx) { struct L : B { int m() { return [&] { int (h)(bx); return 0; }(); } }; return L().m(); }
