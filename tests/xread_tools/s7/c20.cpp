struct K{K();K(int);K&operator=(int);};int f(int o,int q){auto x=K();auto y=K();(o ? x : y) = q;return 0;}
