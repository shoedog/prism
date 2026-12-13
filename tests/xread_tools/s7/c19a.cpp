int f(int o,int*q){int a=1,b=2;int*x=&a,*y=&b;(o ? x : y) = q;return *x+*y;}
