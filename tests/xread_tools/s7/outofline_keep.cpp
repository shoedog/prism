namespace N { int DROP(int); int replaced(); }
// keep NO_DROP
// keep DROP(...) replaced()
// end
int N::DROP(int z = []{
    struct Local {
        int run(int c) {
            int x = 1, y = 2;
            (c ? x : y) = 4;
            return x;
        }
    };
    return Local{}.run(1);
}()) { return 7; }
