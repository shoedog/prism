enum E{A,B};int f(int o,E q){E x=A,y=B;(o ? x : y) = q;return x+y;}
