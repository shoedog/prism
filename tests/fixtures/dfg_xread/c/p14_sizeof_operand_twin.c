#include <stdlib.h>
struct S { int v; };
void use(struct S *);
void f(struct S *q) { // @P14:O f @P14:D q
    struct S *p = malloc(sizeof *p); // @P14:N q tok=p#2
    p = q; // @P14:U:exact:RED/x-read:sizeof_operand_twin_of_later_alias main=exact
    use(p);
}
