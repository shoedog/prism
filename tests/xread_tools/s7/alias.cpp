void use(int *);
int f(int *p, int q) {
    int *o = p;
    int x = 1, y = 2;
    (o ? x : y) = q;
    use(p); use(o);
    return x + y;
}
