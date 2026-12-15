#include <stdio.h>
static void check(int n) {
    struct V { int member[n]; };
    struct V a[2], *p = a;
    size_t s = sizeof(*p++);
    printf("n=%d size=%zu advanced=%d\n", n, s, p == a+1);
}
int main(void) { check(3); check(7); }
