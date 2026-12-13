namespace N { using DROP = int; using Other = int; }
#ifndef NO_DROP
#define DROP(...) Other(0)
#endif
auto n = new N::DROP /* gap */ ([]{
    struct Local {
        constexpr int run(int c) {
            int x=0, y=1;
            (c ? x : y) = 1;
            return x;
        }
    };
    return Local{}.run(1);
}());
