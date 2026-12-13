#include "s7_types.h"
int f(hint o,hint q){hint x=1,y=2;(o ? x : y) = q;return x+y;}
