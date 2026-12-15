#include "widen_types.h"
void f() { if (int x = 1) {} [&] { int (n)(x); }(); }
