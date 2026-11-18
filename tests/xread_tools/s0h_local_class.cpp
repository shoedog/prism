int f() { return sizeof([] { struct L { int g() { int x=1; return x; } }; return L{}; }()); }
