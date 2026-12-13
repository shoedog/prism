#include "widen_types.h"
void f() { [x=[]{ int (m)(x); return 1; }()]{ int (n)(x); }(); }
