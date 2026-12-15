#include "ty.h"
int f(int o,int x,int y) { (o?x:y) = sizeof(size_t)+sizeof(size_t); return x; }
int g(int o,int x,int y) { (o?x:y) = sizeof(counter_type)+sizeof(counter_type); return x; }
