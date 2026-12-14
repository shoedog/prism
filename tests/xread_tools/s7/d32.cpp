int f(int o,int q){int x=1,y=2;int*px=&x,*py=&y;(o ? *px : *py) = q;return x+y;}
