struct K{K();K(int);K&operator=(int);};
#define DECLX K x
int f(int o,int q){int x=1,y=2;{DECLX;(o ? x : y) = q;}return x+y;}
