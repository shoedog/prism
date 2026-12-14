int plain(int o, int q) {
    int x = 1, y = 2;
    (o ? x : y) = q;
    return o;
}
int post(int o, int q) {
    int x = 1, y = 2;
    (o ? x : y) = o++;
    return o;
}
int pre(int o, int q) {
    int x = 1, y = 2;
    (o ? x : y) = ++o;
    return o;
}
int inner(int o, int q) {
    int x = 1, y = 2;
    (o++ && q ? x : y) = 1;
    return o;
}
int literal(int o, int x, int y) { (o ? x : y) = /* o */ 'o' + sizeof("x y o"); return x; }
int branch(int o,int x,int y) { (o ? x : y) = y; return x; }
int twice(int o,int x,int y,int q) { (o ? x : y) = q + q; return x; }
