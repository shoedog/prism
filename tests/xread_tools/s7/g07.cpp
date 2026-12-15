struct K{K();K(int);K&operator=(int);};int f(int o,int q){int x=1,y=2;{extern K x;(o ? x : y) = q;}return x+y;}
