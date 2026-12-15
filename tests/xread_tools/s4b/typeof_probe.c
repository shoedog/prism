#include <stdio.h>
int main(int argc, char **argv) {
    int n = argc + 1, m = 1;
    int a[3][n], (*p)[n] = a;
    (void)sizeof(__typeof__(m++));
    printf("fixed sizeof m=%d\n", m);
    (void)sizeof(__typeof__(*p++));
    printf("VM sizeof advanced=%d\n", p == a+1);
    p = a;
    (void)_Alignof(__typeof__(*p++));
    printf("VM alignof advanced=%d\n", p == a+1);
    __typeof__(*p++) v;
    printf("VM declaration advanced=%d size=%zu\n", p == a+1, sizeof v);
    (void)_Alignof(__typeof__(m++));
    __typeof__(m++) fixed;
    printf("fixed alignof/declaration m=%d size=%zu\n", m, sizeof fixed);
}
