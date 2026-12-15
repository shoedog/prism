int g();
void use(int);
int f(int o) {
    int x = 1, y = 2;
    (o ? x : y) = g();
    use(x); use(y); use(o);
    return 0;
}
int g() { int r = 3; return r; }
