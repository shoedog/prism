#ifndef NO_DROP
// keep DROP(...) replaced = 0
#endif
void test() {
    int DROP(({
        struct Local {
            int run(int c) {
                int x = 1, y = 2;
                (c ? x : y) = 4;
                return x;
            }
        };
        Local{}.run(1);
    }));
}
