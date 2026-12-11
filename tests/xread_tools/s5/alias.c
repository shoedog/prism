void sink(int *);
int clean(int o) {
    int u = o;
    int a = 0, b = u++; /*@W01 u#1 gain alias name, C-02 binding write: no twin of o expected */
    return o + a + b;
}
int hazard(int o) {
    int u = o;
    int a = 0, b = u++; /*@W02 u#1 gain alias name, the &o hazard refuses suppression: a twin Def(o) is minted on this line */
    sink(&o);
    return o + a + b;
}
int first(int o) {
    int u = o;
    int n = u++; /*@W03 u#1 present today's def on an alias name: the twin decision here must not change */
    return o + n;
}
