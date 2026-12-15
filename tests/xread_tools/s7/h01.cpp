#define WRAP(...) __VA_ARGS__
WRAP(int f(int o,int q){int x=1,y=2;(o ? x : y) = q;return x+y;})
