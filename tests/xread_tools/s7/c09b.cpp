template<class T>int f(int o,int q){int x=1,y=2;(o ? x : y) = q;return x+y;}int g(){return f<int>(1,2);}
