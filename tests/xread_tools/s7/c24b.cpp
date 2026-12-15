#include "s7_types.h"
int f(HB o,int q){int x=1,y=2;(o ? x : y) = q;return x+y;}
