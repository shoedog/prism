#include "widen_types.h"
int f(int o) { return [x = o] { int (n)(x); return n; }(); }
