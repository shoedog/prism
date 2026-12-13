#define INSTALL using x = int
void f(int x) { [&]{ INSTALL; int (n)(x); }(); }
