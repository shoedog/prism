#include "widen_types.h"
int f(int o) { for (int x = 0; x < 1; x++) {} return [&] { int (h)(x); return 0; }(); }
