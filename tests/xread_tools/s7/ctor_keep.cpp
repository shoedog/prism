#ifndef NO_DROP
// keep IGNORE(...) other(0)
#endif
struct Container {
    int IGNORE;
    int other;
    Container(): IGNORE([] {
        struct Item {
            int run(int c) {
                int x=0, y=1;
                (c ? x : y) = 4;
                return x;
            }
        };
        return Item{}.run(1);
    }()) {}
};
