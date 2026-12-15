// Clang reads the disabled __based as a cast and * as multiplication.
using __based = int;
int p = 1;
#define INIT int Alias; int value =
#ifndef NO_DROP
#define __based(...) 0
#endif
typedef INIT __based([]{
    struct Local {
        constexpr int run(int c) {
            int x=0, y=1;
            (c ? x : y) = 1;
            return x;
        }
    };
    return Local{}.run(1);
}()) *p;
