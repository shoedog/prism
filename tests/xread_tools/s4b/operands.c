struct File { int member; };
union Word { int member; };
enum Code { Good };
typedef int Alias;
int unknown(void);
int test(int m, int n, int (*p)[n], int o) {
    int a = sizeof(__typeof__(m++));
    int b = sizeof(__typeof__(*p++));
    int c = _Alignof(__typeof__(m++));
    int d = _Alignof(__typeof__(*p++));
    __typeof__(m = 10) x;
    __typeof__(*p++) y;
    int e = sizeof(/* target */ o = 1);
    int f = sizeof(__typeof__(o = 2));
    int g = sizeof(({ asm("" : "=r"(o), "+r"(m)); 0; }));
    int h = sizeof(int[n++]);
    int i = sizeof(int (*)[n++]);
    int j = sizeof(*p++);
    int fixed[4];
    int k = sizeof(fixed);
    struct File *pf;
    union Word *pw;
    enum Code *pc;
    int l = sizeof(*pf++) + sizeof(*pw++) + sizeof(*pc++);
    struct Local { int v[4]; } *ls;
    union LocalWord { short v; } *lu;
    enum LocalCode { Ok } *le;
    int q = sizeof(*ls++) + sizeof(*lu++) + sizeof(*le++);
    struct Opaque *incomplete;
    int r = sizeof(*incomplete++);
    { struct File; struct File *shadow; int s = sizeof(*shadow++); }
    { struct Dynamic { int v[n]; } *dynamic; int s = sizeof(*dynamic++); }
    { int (*m)[n] = p; int s = sizeof(__typeof__(*m++)); }
    Alias alias = 0;
    int t = sizeof(alias++);
    int u = sizeof(unknown());
    return sizeof(m++);
}
void fixed_pointer(int (*fp)[4], int *ptr) {
    int a = sizeof(__typeof__(*fp++));
    int b = sizeof(ptr++);
}
void statement(int o) { (void)sizeof(o = 1); }
