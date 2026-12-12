#include "widen_types.h"
int bx;
struct S : B { int m() { return [=] { int (h)(bx); return 0; }(); } };
