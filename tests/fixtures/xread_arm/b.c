int a(int);
int b(int o) {
    int first = 0, later = o++;
    return a(o) + first + later;
}
int other(int q) {
    q = 2;
    return q;
}
int idle(void) { return 0; }
