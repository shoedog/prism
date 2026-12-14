int f(int o,int q){int x=1,y=2;auto l=[&]{return q;};(o ? x : y) = q;return x+y+l();}
