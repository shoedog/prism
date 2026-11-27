#define STEP(v) ((v) = 1)
#define CONDITION (1 + 2)
int f(int o, int u) {
    int a = _Generic(/*control*/ (o = 11), int: o, default: u);
    a += _Generic((o = 12), int: (u = 13), default: 0);
    int b = _Alignof(int[(o = 14)]);
    b += __alignof__(int[(o = 15)]);
    int bare = _Alignof(o = 16);
    int c = __builtin_constant_p(({ int dead = 17; o = 18; dead; }));
    c += __builtin_constant_p(o = 19);
    int d = __builtin_choose_expr(/*first*/ 0, (o = 20), (u = 21));
    d += __builtin_choose_expr((2 < 3), (u = 22), ({ int tmp = 23; o = 24; tmp; }));
    d += __builtin_choose_expr(CONDITION, (u = 25), (o = 26));
    int e = _Generic(0, int: (u = 27), default: ({ int name = 28; o = 29; name; }));
    int g = 0 ? ({ int gone = 30; o = 31; gone; }) : (u = 32);
    int h = _Generic(o, int: (u = 33), default: (o = 34));
    int i = _Generic(0, int: STEP(o), default: 0);
    int j = __builtin_classify_type(o = 35);
    int k = __builtin_object_size((o = 36, &u), 0);
    __builtin_assume((o = 37));
    asm("" : "=r"(o), "+r"(u));
    int m = __builtin_constant_p(({ asm("" : "=r"(o), "+r"(u)); 0; }));
    return a+b+bare+c+d+e+g+h+i+j+k+m;
}
void standalone(int o) {
    (void)_Generic((o = 1), int: 0, default: 0);
}
