#include "types.h"
#define WRAP(x) ((hidden_t)(x))
static int f(int a) { return a; }
int run(void) { return WRAP(f(1)); }
