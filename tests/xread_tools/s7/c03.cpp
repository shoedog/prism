struct K{K&operator=(int);};int f(int o,int q){K x,y;(o ? x : y) = q;return 0;}
