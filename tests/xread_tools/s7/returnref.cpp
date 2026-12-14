int& f(){ static int x=0; int y=1,c=1; (c ? x : y)=1; return x; }
