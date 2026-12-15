int use(int);
int g(int);
struct S { int len; int buf[4]; };
#define NEXT(p) (*(p)++)
#define ID(x) (x)

int later(int o, const char *p) {
    int a = 0, b = o++; /*@A01 o#1 gain later declarator, postfix */
    int c = 0, d = *p++; /*@A02 p#1 gain later declarator, deref read of the updated pointer */
    int e = 0, f = --o; /*@A03 o#1 gain later declarator, prefix */
    return a + b + c + d + e + f + *p;
}

int masked(int o, int i, int *arr, struct S *s, struct S v) {
    int a = arr[i++]; /*@A04 i#1 gain first declarator: the legacy walk stops at the subscript */
    int b = s->len + o++; /*@A05 o#1 gain first declarator: the arrow masks the legacy walk */
    int c = v.len + o--; /*@A06 o#1 gain first declarator: the dot masks the legacy walk */
    int d = g(o++); /*@C01 o#1 present first declarator, already reached */
    int e = *arr++; /*@C02 arr#1 present first declarator deref update, already reached */
    return a + b + c + d + e;
}

int for_init(int o) {
    int t = 0;
    for (int i = 0, j = o++; i < j; i++) { /*@A07 o#1 gain for-init later declarator */ /*@C03 i#3 absent the for update clause is not inside a declaration */
        t += use(i);
    }
    return t + o;
}

int nested_statement(int o) {
    int a = 0, n = ({ o++; o; }); /*@A08 o#1 gain statement expression in a later declarator */
    int m = ({ o--; o; }); /*@C04 o#1 present statement expression in a first declarator (p31 analog) */
    return a + n + m;
}

int siblings(int o, int i, int *arr) {
    int k = 0, m = o++, z; /*@A09 o#1 gain later declarator before an uninitialized sibling */ /*@C05 z#1 absent a later uninitialized sibling gets no def */
    int a = 0, b = arr[i++]; /*@A10 i#1 gain plain update inside an index, later declarator */ /*@C06 arr#1 absent the array base is read */
    int c = 0, d = ++arr[i]; /*@C07 arr#1 absent path update keeps today's contributions (none) */ /*@C08 i#1 absent index read */
    int q = ++arr[i]; /*@C09 arr#1 unchanged path update in a first declarator keeps today's contributions */
    z = k + m + a + b + c + d + q;
    return z;
}

int standalone(int o, int i, int *arr) {
    o++; /*@C10 o#1 absent standalone update (#839) */
    ++arr[i]; /*@C11 arr#1 absent standalone path update */
    use(arr[i++]); /*@C12 i#1 absent update in an expression statement */
    o = arr[i--]; /*@C13 i#1 absent update in an assignment value */
    return o;
}

int evaluation(int o, int n, int (*vp)[n]) {
    int a = 0, b = sizeof(o++); /*@C14 o#1 absent fixed sizeof operand is never evaluated */
    int c = 0, d = sizeof(*vp++); /*@C15 vp#1 absent VLA-typed sizeof operand is a whole-operand PIN: no gain */
    int e = sizeof(o++); /*@C16 o#1 absent the S4b removal is not resurrected */
    int f = sizeof(*vp++); /*@C17 vp#1 present the S4b PIN keeps today's def, multiplicity unchanged */
    int h = 0, i = _Generic(o++, int: 1, default: 0); /*@C18 o#1 absent _Generic controlling expression (S4a) */
    return a + b + c + d + e + f + h + i;
}

int macros(int o, const char *p) {
    int c = NEXT(p); /*@C19 p#1 present macro-hidden update in a first declarator is preserved (p26 analog) */
    int a = 0, d = NEXT(p); /*@C20 p#1 absent a macro-expanded update is not newly inferred */
    int e = 0, f = ID(o++); /*@C21 o#1 absent update spelled inside a recognized macro invocation: opaque, no gain */
    return a + c + d + e + f;
}

int bounds(int o) {
    int w[o++]; /*@Q01 o#1 decision declarator VLA bound: CONTRACT e04 and L2 PIN T064 say no def */
    int a = 0, b = sizeof(int[o++]); /*@Q02 o#1 decision VLA type bound under sizeof: CONTRACT e05 says no def, DESIGN F8 says 11.1 */
    return a + b + (int)sizeof(w);
}
