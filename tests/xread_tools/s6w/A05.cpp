int x; struct C { void f(){ [&]{ int (n)(x); }(); } using x = int; };
