int g(int);

void h21_lambda(int x) {
    int arr[16] = {0};
    (void)(([&]{int (*pa)[16]=&arr; int *n=0;return 1;}())); /*@I01 pa#1 gain H21 as swept: statement in an invoked lambda under a void cast */ /*@I02 n#1 unchanged a parsed pointer declaration beside it keeps its span */
    (void)x;
}

void h21_sizeof(int x) {
    int arr[16] = {0};
    (void)(sizeof(([&]{int (*pa)[16]=&arr; int *n=0;return 1;}()))); /*@I03 pa#1 absent H21 under sizeof: never evaluated (11.3) */
    (void)x;
}

void h61_noexcept(int x) {
    int arr[16] = {0};
    (void)(noexcept(([&]{int (*pa)[16]=&arr; int (n)(x);return 1;}()))); /*@I04 pa#1 absent H61 under noexcept: never evaluated (11.3) */ /*@I05 n#1 absent H61 under noexcept */
    (void)x;
}

void h61_cast_bound(int x) {
    int arr[16] = {0};
    (void)(((void)(int (*)[((([&]{int (*pa)[16]=&arr; int (n)(x);return 1;}()))&7)+1])0,1)); /*@I06 pa#1 gain H61 context: lambda invoked in an evaluated cast-type bound */ /*@I07 n#1 absent H61 as swept: the argument is a variable of the enclosing function (open form) */
    (void)x;
}

void h63_later(int x) {
    int arr[16] = {0};
    (void)(([&]{int (*pa)[16]=&arr; int (n)(x), (m)(x);return 1;}())); /*@I08 n#1 absent H63 as swept, first declarator (open form) */ /*@I09 m#1 absent H63 as swept, later declarator (open form) */
    (void)x;
}

void h65_noinit_later(int x) {
    int arr[16] = {0};
    (void)(([&]{int (*pa)[16]=&arr; int (n), (m);return 1;}())); /*@I10 n#1 absent H62 uninitialized first name keeps today's state */ /*@I11 m#1 absent H65 uninitialized later name keeps today's state */
    (void)x;
}

void h66_array_ref(int x) {
    int arr[16] = {0};
    (void)(([&]{int (*pa)[16]=&arr; int (&n)[16](arr);return 1;}())); /*@I12 n#1 gain H66 as swept: reference to array, direct-init after an array suffix */
    (void)x;
}

void h67_choose(int x) {
    int arr[16] = {0};
    (void)(__builtin_choose_expr(1,(([&]{int (*pa)[16]=&arr; int (&n)[16](arr);return 1;}())),0)); /*@I13 n#1 gain H67 as swept: the selected arm of a choose expression (decision 34 allow-list) */
    (void)x;
}

void h68_cast_bound(int x) {
    int arr[16] = {0};
    (void)(((void)(int (*)[((([&]{int (*pa)[16]=&arr; int (&n)[16](arr);return 1;}()))&7)+1])0,1)); /*@I14 n#1 gain H68 as swept: evaluated cast-type bound */
    (void)x;
}

void h69_choose(int x) {
    int arr[16] = {0};
    (void)(__builtin_choose_expr(1,(([&]{int (*pa)[16]=&arr; int (*n)[2](0);return 1;}())),0)); /*@I15 n#1 gain H69 as swept: pointer to array, literal direct-init, selected choose arm */
    (void)x;
}

void h70_literal(int x) {
    int arr[16] = {0};
    (void)(([&]{int (*pa)[16]=&arr; int (*n)[2](0);return 1;}())); /*@I16 n#1 gain H70 as swept: pointer to array, literal direct-init */
    (void)x;
}

void h70_noinit(int x) {
    int arr[16] = {0};
    (void)(([&]{int (*pa)[16]=&arr; int (*n)[2], (*m)[2];return 1;}())); /*@I17 n#1 absent H70 uninitialized pointer to array keeps today's state */ /*@I18 m#1 absent H70 uninitialized later pointer to array */
    (void)x;
}

void h27_array(int x, int y) {
    (void)(([&]{int (nested[2])={x,y};return nested[0];}())); /*@I19 nested#1 unchanged H27 with a plain name: array object keeps its proxy span */
}

void h35_rvalue_ref(int x) {
    (void)(([&]{int (&&nested)=static_cast<int&&>(x);return nested;}())); /*@I20 nested#1 present H35 with a plain name: the exact def exists today */
}
