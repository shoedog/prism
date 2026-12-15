typedef int T;
typedef unsigned long size_t;
struct S { int v; S(int); };
struct x1 {};
int g(int);
int &ref(int &);

int typedef_led(int o) {
    int two[2] = {o, 1};
    T (t1) = o; /*@N01 t1#1 unchanged typedef-led T(x)=o stays with #833 */
    T t2(o); /*@N02 t2#1 unchanged typedef-led T x(y) stays with #833 */
    S (s1) = 3; /*@N03 s1#1 unchanged class-typed parenthesized declarator stays with #833 */
    T (*t3)[2] = &two; /*@N04 t3#1 absent typedef-led pointer to array: the keyword gate refuses (pair of A02) */
    T (&t4)[2] = two; /*@N05 t4#1 absent typedef-led reference to array: the keyword gate refuses (pair of A01) */
    size_t (*t5)[2] = 0; /*@N06 t5#1 absent the grammar calls size_t a primitive type, but it is a typedef name */
    return t1 + t2 + s1.v + (*t3)[0] + t4[0] + (t5 == 0);
}

int ordinary_expressions(int o, int x, int *p, int a[4]) {
    g(x); /*@N07 g#1 absent ordinary call: the callee */ /*@N08 x#1 absent ordinary call: the argument */
    ref(x) = 3; /*@N09 x#1 unchanged call-shaped target keeps its whole bundle (11.2) */
    *p = 1; /*@N10 p#1 unchanged dereference store keeps its span (12.2) */
    (&o)[0] = 2; /*@N11 o#1 unchanged address-of target keeps today's state */
    a[x] = 3; /*@N12 a#1 unchanged array store keeps its a[] span */ /*@N13 x#1 unchanged subscript index keeps today's state */
    int v = a[x] + *p + (&o)[0]; /*@N14 a#1 unchanged array read in an initializer keeps today's state */
    return v;
}

int cast_expressions(int o, int x, int y) {
    int(g(x)); /*@N15 g#1 absent a cast of a call is an expression, not a declaration of g */
    int(x) + 1; /*@N16 x#1 absent a cast in a sum is an expression */
    int(o), y++; /*@N17 o#1 absent a comma expression whose second operand is an update is not a declaration */
    return o + x + y;
}

int phantoms(int a, int b, int c, int y) {
    a * g(y); /*@N18 g#1 unchanged the product-shaped statement (plan pair a-star-x-of-y) keeps today's state */
    a < b > c; /*@N19 c#1 unchanged the chained comparison (plan pair a-less-b-greater-c) keeps today's state */
    return a + b + c + y;
}

int prototypes(int o) {
    int (f1)(T); /*@N20 f1#1 absent parenthesized prototype with a bare type name: same tree as A06 (pair of A06) */
    int (f2)(); /*@N21 f2#1 absent parenthesized prototype with no parameters */
    int (f3)(int v = 3); /*@N22 f3#1 unchanged prototype with a defaulted parameter is a parsed declaration */ /*@N23 v#1 unchanged defaulted prototype parameter name gains nothing */
    int (f4)(T v); /*@N24 f4#1 unchanged prototype with a named typedef parameter is a parsed declaration */
    int (*f5)(T); /*@N25 f5#1 absent pointer to function, uninitialized: same tree as a direct-initialized pointer */
    return o;
}

int local_type(int o) {
    {
        struct o {};
        int (h1)(o); /*@N26 h1#1 absent the argument names a block-scope type, so this is a prototype (clang: FunctionDecl) */
    }
    return o;
}

int hidden_type(int x1) {
    int (h2)(x1); /*@N27 h2#1 absent the parameter hides a file-scope type of the same name: refused by the type-spelling belt (accepted loss) */
    return h2;
}

int range_and_catch(int o) {
    int arr[2] = {o, 1};
    int t = 0;
    for (int v : arr) { t += v; } /*@N28 v#1 unchanged range-for declarator keeps its baseline (D12) */
    try { throw 1; } catch (int e) { t += e; } /*@N29 e#1 unchanged catch declarator keeps its baseline (D13) */
    return t;
}
