struct B{explicit operator bool();};int f(B o,int q){int x=1,y=2;(o ? x : y) = q;return x+y;}
