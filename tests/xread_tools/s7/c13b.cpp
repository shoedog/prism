int f(int o,int q){int x=1,y=2;(o ? (int&)x : y) = q;return x+y;}
