int&ref(int&v);int f(int o,int q){int x=1,y=2;(o ? ref(x) : ref(y)) = q;return x+y;}
