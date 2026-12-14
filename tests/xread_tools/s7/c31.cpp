int f(int o,int q){static int x=1;volatile int y=2;(o ? x : y) = q;return x+y;}
