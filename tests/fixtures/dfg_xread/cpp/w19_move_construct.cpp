#include <utility>
struct S { int n = 1; S() = default; S(S&& x) { x.n = 0; } };
void use(const S&);
void f() { // @W019:O f
    S o; // @W019:D o
    S n = std::move(o); // @W019:X o tok=o#1
    use(o); // @W019:U:exact:RED/x-read:class_type_move_out_of_model_s11
    use(n);
}
