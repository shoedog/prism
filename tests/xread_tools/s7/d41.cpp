template<int o>int f(int q){int x=1,y=2;(o ? x : y) = q;return x+y;}int g(){return f<1>(2);}
