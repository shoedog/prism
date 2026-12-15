int f() {
    int a[2] = {1, 2};
    int (&r)[2] = a;
    r[0] = 7;
    return a[0];
}
