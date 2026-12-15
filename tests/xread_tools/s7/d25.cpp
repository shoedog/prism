struct K{K();K(int);K&operator=(int);};int f(int o,int q){K x,y;(K&)(o ? x : y) = q;return 0;}
