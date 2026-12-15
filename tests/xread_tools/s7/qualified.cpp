namespace N {
    struct IGNORE { explicit IGNORE(int); IGNORE(); };
    struct other { explicit other(int); other(); };
}
#ifndef NO_DROP
#define IGNORE(...) other(0)
#endif
struct Both : N::IGNORE, N::other {
    Both(): N::IGNORE([] {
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
