#include "widen_types.h"
int bx;
struct S : B { int y = [=] { int (h)(bx); return 0; }(); };
