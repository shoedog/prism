int c_forms(int o, int x) {
    int two[2] = {o, 1};
    int (*pa)[2] = &two; /*@K01 pa#1 unchanged C parses the pointer to array as a declaration: this slice does not run for C */
    int (n) = x; /*@K02 n#1 present C parses the parenthesized name as a declaration */
    int (u); /*@K03 u#1 unchanged C uninitialized parenthesized name keeps today's state */
    for (int (i) = 0; i < 3; i++) { o += i; } /*@K04 i#1 present C for-init declaration */
    u = n;
    return (*pa)[0] + u + o;
}
