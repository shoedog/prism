#include <typeinfo>
struct Poly { virtual ~Poly(); };
struct Fn { template <class F> Fn(F) {} };
int use(int);
#define ID(x) (x)

int later(int o) {
    int a = 0, b = o++; /*@A01 o#1 gain later declarator */
    return a + b + o;
}

int for_init(int o) {
    int t = 0;
    for (int i = 0, j = o--; i < j; ++i) { /*@A02 o#1 gain for-init later declarator */ /*@C01 i#3 absent the for update clause is not inside a declaration */
        t += use(i);
    }
    return t + o;
}

int masked(int o, int i, int *arr) {
    int a = arr[i++]; /*@A03 i#1 gain first declarator: the legacy walk stops at the subscript */
    if (int v = o++) { /*@A04 o#1 gain condition declaration */
        use(v);
    }
    return a + o;
}

int lambdas(int o, int k) {
    int a = 0, b = [&]() { o++; return o; }(); /*@A05 o#1 gain immediately invoked initializer lambda, later declarator */
    Fn f0 = []() {}, f1 = [&]() { k++; }; /*@A06 k#1 gain deferred initializer lambda, later declarator */
    Fn g0 = []() {}, g1 = [x = o--]() { return x; }; /*@A07 o#1 gain init-capture update, later declarator */
    auto keep = [&]() { k--; }; /*@C02 k#1 present first-declarator lambda body, already reached (p32 analog) */
    use([&]() { o++; return o; }()); /*@C03 o#1 absent lambda outside any declaration (#839) */
    return a + b + k;
}

int local_class(int o) {
    int a = 0, b = [&]() {
        struct L {
            int m(int n) {
                n++; /*@C04 n#1 absent the carrier stops at the local-class method */
                int t = 0, u = n--; /*@A08 n#1 gain the method's own declaration is a carrier */
                return t + u + n;
            }
        };
        return L().m(o);
    }();
    return a + b;
}

int evaluation(int o, Poly *pb) {
    int a = 0, b = sizeof(o++); /*@C05 o#1 absent fixed sizeof operand is never evaluated */
    const std::type_info *t0 = nullptr, *t1 = &typeid(o++); /*@C06 o#1 absent scalar prvalue typeid operand is never evaluated */
    const std::type_info *t2 = nullptr, *t3 = &typeid(*pb++); /*@C07 pb#1 absent polymorphic glvalue typeid operand is a whole-operand PIN: no gain */
    int c = 0, d = noexcept(o++); /*@C08 o#1 absent noexcept operand (S4a) */
    int e = sizeof(o++); /*@C09 o#1 absent the S4b removal is not resurrected */
    int h = 0, i = ID(o++); /*@C10 o#1 absent update spelled inside a recognized macro invocation: opaque, no gain */
    return a + b + c + d + e + h + i + (t0 == t1) + (t2 == t3);
}

struct Counter {
    int m;
    int bump() {
        int a = 0, b = m++; /*@A09 m#1 gain bare implicit member (decision 12.3) */
        int c = 0, d = this->m++; /*@C11 m#1 absent path update keeps today's contributions (none) */
        return a + b + c + d;
    }
};

int standalone(int o, int i, int *arr) {
    o++; /*@C12 o#1 absent standalone update (#839) */
    ++arr[i]; /*@C13 arr#1 absent standalone path update */
    use(arr[i++]); /*@C14 i#1 absent update in an expression statement */
    int a = 0, b = ++arr[i], z; /*@C15 arr#1 absent path update keeps today's contributions (none) */ /*@C16 z#1 absent a later uninitialized sibling gets no def */
    return o + a + b;
}
