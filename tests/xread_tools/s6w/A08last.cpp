#include "widen_types.h"
void f(int x) { [&]{ int (m)(T), (n)(x); }(); }
