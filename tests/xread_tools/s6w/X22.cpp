#include "widen_types.h"
int f() { return [&] { int (*p)[2] = 0, (m)(hq); return m + (p == 0); }(); }
