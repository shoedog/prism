#include "widen_types.h"

int w05(int o) { int x = o; return [=] { int (n)(x); return n; }(); }
int w06(int x) { return [x] { int (n)(x); return n; }(); }
int w07(int x) { return [&x] { int (n)(x); return n; }(); }
int w08(int x) { return [&] { return [&] { int (n)(x); return n; }(); }(); }
int w09(int x) { int r = [&] { int (n)(x); return n; }(); return r; }
int w10(int o) { int x = o, y = [&] { int (n)(x); return n; }(); return y; }
struct S : B { int w11(int bx) { return [=] { int (n)(bx); return n; }(); } };
struct K { int k; int w12(int x) { return [this, x] { int (n)(x); return n + k; }(); } };
int w13(int x) { return [&]() { int (n)(x); return n; }(); }
int w14(int x) { return [&] { return ({ int (n)(x); n; }); }(); }
template<class U> int w15(U o, int x) { return [&] { int (n)(x); return n; }() + o; }
