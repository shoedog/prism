#include "widen_types.h"
void f(int x) { [&]{ using A::x; int (n)(x); }(); }
