void reference() {
    auto&& thunk = [] {
        int c = 1, x = 0, y = 0;
        (c ? x : y) = 1;
        return x;
    };
    thunk();
}
template<class F> int &slot(F fn) { static int n = fn(); return n; }
void target() {
    slot([] {
        int c = 1, x = 0, y = 0;
        (c ? x : y) = 1;
        return x;
    }) = 9;
}
void unevaluated() {
    (void)sizeof([]{
        int c = 1, x = 0, y = 0;
        (c ? x : y) = 1;
        return x;
    });
}
auto global = [] {
    int c = 1, x = 0, y = 0;
    (c ? x : y) = 1;
    return x;
};
