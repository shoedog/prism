void vp(int x, int y) {
    int *volatile o=&x;
    (o ? x : y) = 1;
}
void va(int x, int y) {
    _Atomic int o=1;
    (o ? x : y) = 1;
}
void pa(int x, int y) {
    int * _Atomic o=&x;
    (o ? x : y) = 1;
}
void p19(int o, int q) {
    static int x=1;
    volatile int y=2;
    (o ? x : y) = q;
}
void ptr(int x,int y) { int *o=&x; (o ? x : y)=1; }
void nested(int x,int y) { int * _Atomic *o=nullptr; (o ? x : y)=1; }
void cv(int x,int y) { int *const *volatile o=nullptr; (o ? x : y)=1; }
