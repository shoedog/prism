#include "widen_types.h"
void f() { int r[1] = {}; for (int x : r) {} [&] { int (n)(x); }(); }
