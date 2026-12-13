#include "widen_types.h"
int f(int o) { { int x = o; (void)x; } return [&] { int (h)(x); return 0; }(); }
