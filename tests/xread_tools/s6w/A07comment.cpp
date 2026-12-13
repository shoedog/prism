#include "widen_types.h"
void f() { [&]{
  // hidden \
  int x = 1;
  int (n)(x);
}(); }
