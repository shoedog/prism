int g_sf;
struct FN { int &operator()(int) { return g_sf; } };
struct H { FN fn; FN *pf; FN arr[2]; };
int stored_functor_f(int o) {
    FN f0; H h{f0, &f0, {f0, f0}};
    H *ph = &h;
    h.fn(o) = 1;
    ph->fn(o) = 2;
    h.arr[0](o) = 3;
    (*h.pf)(o) = 4;
    int k = (h.fn(o) = 5);
    return k + g_sf;
}
