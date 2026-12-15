int f(int o) {
    using A = decltype(o = 41);
    int a = static_cast<decltype(o = 42)>(o);
    bool b = noexcept(/*operand*/ o = 43);
    b = noexcept(o = 44);
    bool r = requires { o = 45; };
    [[assume((o = 46))]];
    using T = decltype([k = (o = 47)] () mutable {
        k = 48;
        struct L { int m(int v) { v = 49; return noexcept(v = 50); } };
        return k;
    }());
    auto live = [k = (o = 51)] () mutable { k = 52; return k; };
    int align = __alignof__(int[(o = 53)]);
    noexcept(o++);
    return a + b + r + live() + align;
}
void standalone(int o) {
    (void)static_cast<decltype(o = 1)>(o);
}
