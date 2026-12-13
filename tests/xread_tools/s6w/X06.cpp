#include "widen_types.h"
int f(int o) { auto l = [&] { int (h)(x); return 0; }; int x = o; return l() + x; }
