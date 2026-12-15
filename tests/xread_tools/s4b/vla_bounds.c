#include <stdio.h>

int main(void) {
    int size = 2, ty = 2, decl = 2, cast = 2, literal = 2;
    int rows = 2, cols = 3, ptr = 2, skip = 2;
    int a = sizeof(unsigned int[size++]);
    __typeof__(int[ty += 1]) t;
    int d[decl += 1];
    void *p = 0;
    (void)(int (*)[cast += 1])p;
    (void)(int (*)[literal += 1]){p};
    int b = sizeof(unsigned int[rows++][cols++]);
    int (*q)[ptr += 1] = p;
    int c = sizeof(int (*)[skip++]);
    int n = 2;
    int h = sizeof(int[n++]);
    printf("sizeof=%d typeof=%d declaration=%d cast=%d compound=%d rows=%d cols=%d pointer=%d skipped=%d n=%d\n",
           size, ty, decl, cast, literal, rows, cols, ptr, skip, n);
    return !(size == 3 && ty == 3 && decl == 3 && cast == 3 && literal == 3
             && rows == 3 && cols == 4 && ptr == 3 && skip == 2 && n == 3);
}
