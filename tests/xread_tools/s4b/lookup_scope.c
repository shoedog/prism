#ifdef SPLIT_SCOPE
#define GET_NUMERIC_TYPE(value) } { (void)(value);
#else
#define GET_NUMERIC_TYPE(value) (void)(value);
#endif
struct Config { struct { struct { int flags; } numeric; } data; };
enum { PERCENT_CONFIG = 1 };
int probe(int n, int (*p)[n], struct Config *config) {
    int value = -1;
    int (*initial)[n] = p;
    {
        int datum[2];
        int *p = datum;
        GET_NUMERIC_TYPE(value)
        if (config->data.numeric.flags & PERCENT_CONFIG && value < 0) {
            int k = sizeof(*p++);
            (void)k;
        }
    }
    return p != initial;
}
#include <stdio.h>
int main(void) {
    int rows[2][3];
    struct Config config = {{{1}}};
    printf("advance=%d\n", probe(3, rows, &config));
}
