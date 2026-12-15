struct K{K();K(int);K&operator=(int);};int f(int o,int q){K x;int y=2;(o ? x : y) = q;return y;}
