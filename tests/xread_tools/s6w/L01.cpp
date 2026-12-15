#include "widen_types.h"
int f(int o) { return [&](int x) { int (n)(x); return n; }(o); }
