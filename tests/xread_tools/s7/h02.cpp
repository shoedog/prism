struct K{K();K(int);K&operator=(int);};
#define long K
int f(int o,int q){long x,y;(o ? x : y) = q;return 0;}
