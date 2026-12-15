int f(int q){return [&]{int o=q,x=1,y=2;(o ? x : y) = q;return x+y;}();}
