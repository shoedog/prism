int g(int);
#define ID(x) (x)
#define BOUND 2
#define MKNAME mk

int ref_to_array(int o) {
    int a[2] = {o, 2};
    int (&r)[2] = a; /*@A01 r#1 gain reference to array, the w31 shape (H20) */ /*@C01 a#1 absent initializer value stays a read */
    r[0] = 7;
    return a[0];
}

int ptr_to_array(int o) {
    int arr[16] = {o};
    int (*pa)[16] = &arr; /*@A02 pa#1 gain pointer to array, copy-init (H21) */ /*@C02 arr#1 absent address-of value stays a read */
    return (*pa)[0];
}

int ptr_to_vla(int o) {
    int (*pv)[o] = 0; /*@A03 pv#1 gain pointer to a variable-length array (DESIGN F3 example) */ /*@C03 o#1 absent array bound stays a read */
    return pv == 0;
}

int direct_literal(int o) {
    int (*pb)[2](0); /*@A04 pb#1 gain pointer to array, direct-init with a literal, no capture today (H70) */
    return pb == 0 ? o : 0;
}

int direct_array_suffix(int o) {
    int arr[16] = {o};
    int (&ra)[16](arr); /*@A05 ra#1 gain reference to array, direct-init: parameters cannot follow an array suffix (H66) */ /*@C04 arr#1 absent direct-init argument stays a read */
    return ra[0];
}

int direct_param(int o, int x) {
    int (n)(x); /*@A06 n#1 gain direct-init, the argument is a parameter of this function (H61 form) */ /*@C05 x#1 absent direct-init argument stays a read */
    return n + o;
}

int direct_local(int o) {
    int x = o;
    int (n)(x); /*@A07 n#1 gain direct-init, the argument is the preceding local */
    return n;
}

int direct_literal_scalar(int o) {
    int (k)(7); /*@A08 k#1 gain direct-init of a scalar with a literal */
    return k + o;
}

int keywords_and_bounds(int o) {
    char (*cp)[4] = 0; /*@A09 cp#1 gain keyword char */
    bool (*bp)[2] = 0; /*@A10 bp#1 gain keyword bool */
    double (d)(1.5); /*@A11 d#1 gain keyword double, literal direct-init */
    float (*fp)[2] = 0; /*@A12 fp#1 gain keyword float */
    int (*p2)[2][3] = 0; /*@A13 p2#1 gain two array suffixes */
    int (**pp)[2] = 0; /*@A14 pp#1 gain two pointer operators */
    return (cp == 0) + (bp == 0) + (int)d + (fp == 0) + (p2 == 0) + (pp == 0) + o;
}

int later_direct(int o, int x) {
    int (n)(x), (m)(x); /*@A15 n#1 gain first declarator, direct-init */ /*@A16 m#1 gain later declarator, direct-init (H63) */
    return n + m + o;
}

int later_mixed(int o, int x) {
    int (a) = 1, b(x), (*c)[2] = 0, *d = &o, e; /*@C06 a#1 present first declarator already has its exact def */ /*@A17 b#1 gain later declarator, direct-init, parsed as a call of b */ /*@A18 c#1 gain later declarator, pointer to array */ /*@C07 d#1 unchanged later pointer declarator keeps its deref-shaped span */ /*@C08 e#1 absent later uninitialized name gets nothing */
    e = a + b + (c == 0) + *d;
    return e;
}

int first_uninitialized(int o) {
    int (u), (*v)[2] = 0; /*@C09 u#1 absent first uninitialized name gets nothing */ /*@A19 v#1 gain later pointer to array after an uninitialized first declarator */
    u = o;
    return u + (v == 0);
}

int for_init(int o) {
    int t = 0;
    for (int (i)(0); i < 3; i++) { t += i; } /*@A20 i#1 gain for-init, direct-init with a literal */
    for (int (*p)[2] = 0; p; p = 0) { t += (*p)[0]; } /*@A21 p#1 gain for-init, pointer to array */
    for (int (j) = 0; j < 3; j++) { t += j; } /*@C10 j#1 present for-init name already has its exact def */
    return t + o;
}

int if_init(int o) {
    if (int (*p)[2] = 0; p == 0) { return o; } /*@A22 p#1 gain C++17 init-statement, pointer to array */
    return 0;
}

int in_lambda(int o) {
    int arr[16] = {o};
    return [&] { int (*pa)[16] = &arr; return (*pa)[0]; }(); /*@A23 pa#1 gain statement in an invoked lambda body (H21 context) */
}

int in_statement_expression(int o) {
    int two[2] = {o, 1};
    int n = ({ int (*q)[2] = &two; (*q)[0]; }); /*@A24 q#1 gain statement expression inside a declaration initializer */
    return n;
}

int in_local_class(int o) {
    struct L {
        int m(int k) {
            int two[2] = {k, 1};
            int (&r)[2] = two; /*@A25 r#1 gain inside a local-class method: the method, the enclosing function and the root */
            return r[0];
        }
    };
    return L().m(o);
}

int shadows_parameter(int n, int o) {
    {
        int (*n)[2] = 0; /*@A26 n#1 gain the declared name shadows a parameter; it is still a declaration */
        o += (n == 0);
    }
    return n + o;
}

int macro_values(int o) {
    int two[BOUND] = {o, 1};
    int (*pm)[BOUND] = ID(&two); /*@A27 pm#1 gain macros in the bound and in the initializer value do not affect the declarator */
    return (*pm)[0];
}

int represented(int o, int x) {
    int (n1) = x; /*@C11 n1#1 present plain parenthesized name, copy-init */ /*@C12 int#1 unchanged the keyword span of the call-shaped target is kept (disclosed) */
    int (*p1) = &o; /*@C13 p1#1 unchanged parenthesized pointer keeps its deref-shaped span */
    int (&r1) = o; /*@C14 r1#1 present parenthesized reference */
    int (&&r2) = static_cast<int &&>(x); /*@C15 r2#1 present rvalue reference (H35, H43 with a plain name) */
    int ((dd)) = 1; /*@C16 dd#1 present doubled parentheses */
    int (/*c*/ cm) = 1; /*@C17 cm#1 present comment inside the parentheses */
    return n1 + *p1 + r1 + r2 + dd + cm;
}

int array_objects(int o, int x) {
    int (na[2]) = {x, o}; /*@C18 na#1 unchanged array object keeps its a[] proxy (H27, H37): no bare-name gain */
    int (nb)[2] = {x, o}; /*@C19 nb#1 absent array object with an outer suffix: no bare-name gain (open form) */
    int (*ap[2]) = {&o, &x}; /*@C20 ap#1 unchanged array of pointers keeps today's state */
    return na[0] + nb[0] + *ap[0];
}

int uninitialized(int o) {
    int (u1); /*@C21 u1#1 absent uninitialized parenthesized name */
    int (*u2)[2]; /*@C22 u2#1 absent uninitialized pointer to array */
    int (u3), (u4); /*@C23 u3#1 absent uninitialized first */ /*@C24 u4#1 absent uninitialized later */
    int (u5), (u6) = o; /*@C25 u5#1 absent uninitialized first */ /*@C26 u6#1 present later copy-init already has its exact def */
    u1 = o; u2 = 0; u3 = 1; u4 = 2; u5 = 3;
    return u1 + (u2 == 0) + u3 + u4 + u5 + u6;
}

int conditions(int o) {
    if (int (c) = o) { return c; } /*@C27 c#1 present condition declaration with a plain name already has its exact def */
    while (int (*w)[2] = 0) { return (*w)[0]; } /*@C28 w#1 absent condition declarations are not a host in this slice (open form) */
    return 0;
}

int never_evaluated(int o) {
    int two[2] = {o, 1};
    int s = sizeof(({ int (*q)[2] = &two; 1; })); /*@C29 q#1 absent nothing inside a sizeof operand defines (11.3) */
    bool t = noexcept([&] { int (*h)[2] = &two; return (*h)[0]; }()); /*@C30 h#1 absent nothing inside a noexcept operand defines (11.3) */
    return s + t;
}

int unproved_direct(int o, int x) {
    int t = 0;
    t += [&] { int (n)(x); return n; }(); /*@C31 n#1 absent direct-init argument is a variable of the enclosing function: the value lookup stops at the lambda (open form, H61 as swept) */
    for (int (i)(x); i < 3; i++) { t += i; } /*@C32 i#1 absent the value lookup stops at the for statement (open form) */
    if (o) { int (m)(x); t += m; } /*@C33 m#1 absent the value lookup stops at the if statement (open form) */
    return t;
}

int unproved_expression(int o, int x) {
    int (n)(x + 1); /*@C34 n#1 absent direct-init with a non-literal expression argument is not on the closed list (open form) */
    int (m)(g(x)); /*@C35 m#1 absent a call argument could also be a parameter declaration (open form) */
    return n + m + o;
}

int macro_declarators(int o) {
    int two[2] = {o, 1};
    int (*MKNAME)[2] = &two; /*@C36 MKNAME#1 absent the declared name is spelled as an in-repo macro */
    int (*ID(z))[2] = &two; /*@C37 z#1 absent a macro invocation inside the declarator */
    return (*mk)[0] + (*z)[0];
}
