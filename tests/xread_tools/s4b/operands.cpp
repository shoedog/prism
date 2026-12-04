#include <typeinfo>
struct Poly { virtual ~Poly(); };
struct Over { Poly &operator++(int); };
int test(int o, Poly *p, Over a) {
    auto &scalar = typeid(/* operand */ o++);
    auto &glvalue = typeid(++o);
    auto &poly = typeid(*p++);
    auto &overload = typeid(a++);
    int v = sizeof(({ struct Local { int f(int n) { n = 4; int y = sizeof(n++); return y; } }; 0; }));
    int w = sizeof(({ auto l = [&] { o = 5; }; 0; }));
    return v + w;
}
