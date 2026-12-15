#include "widen_types.h"
int f(int nx) { { using N::nx; return [&] { int (h)(nx); return 0; }(); } }
