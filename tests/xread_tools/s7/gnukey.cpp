#ifndef NO_DROP
#define __attribute__(...)
#endif
__attribute__ /* gap */ ((annotate("kept", []{
    struct Local {
        constexpr int run(int c) {
            int x=0, y=1;
            (c ? x : y) = 1;
            return x;
        }
    };
    return Local{}.run(1);
}()))) int i;
