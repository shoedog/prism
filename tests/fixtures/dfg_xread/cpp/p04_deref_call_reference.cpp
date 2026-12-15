#include <memory>
void use(int);
int *addr(int &x) { return &x; }
void f() { // @P04:O f @P04B:O f
    int o = 0; // @P04B:D o
    *addr(o) = 5; // @P04:D o tok=o#1 @P04B:K
    use(o); // @P04:U:exact:PIN/pin:deref_call_reference_def_stays_s11 @P04B:U:killed:PIN/pin:deref_call_reference_real_def_killed_s11
}
void f2(int v) { // @P04C:O f2
    int w = 0; // @P04D:O f2 @P04D:D w
    *std::addressof(w) = v; // @P04C:D w tok=w#1 @P04D:K
    use(w); // @P04C:U:exact:PIN/pin:deref_addressof_def_stays_s11 @P04D:U:killed:PIN/pin:deref_addressof_real_def_killed_s11
}
