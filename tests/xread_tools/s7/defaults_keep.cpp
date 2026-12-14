// keep NO_DROP
// keep DROP(...) replaced()
//-
struct Host {
    int a, DROP(int z = []{
        struct Local {
            int run(int c) {
                int x = 1, y = 2;
                (c ? x : y) = 4;
                return x;
            }
        };
        return Local{}.run(1);
    }());
};
