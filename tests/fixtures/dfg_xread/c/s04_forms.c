#include <stddef.h>
#include <stdlib.h>
struct S64 { int f; int g; };
enum { EA = 1 };
#define MAXV 10
typedef int (*fn_t)(int);
int handler(int);
void use(int);
void usep(int *);
void usef(fn_t);
int s050(int *o) { // @S050:O s050 @S050:D o @S050B:O s050
    int *u = o; // @S050:K
    int *v = u; // @S050:N o tok=u#1
    *v = 3; // @S050B:D o tok=*v#1
    usep(o); // @S050:U:exact:RED/x-read:alias_chain_read_twin main=killed @S050B:U:alias_unstable:GREEN/guard:alias_chain_storage_twin
    return 0;
}
int s064(int o) { // @S064:O s064 @S064:D o
    int n = (int)offsetof(struct S64, g) + o; // @S064:X o#1
    return n + o; // @S064:U:exact:RED/x-read:offsetof_operand
}
int s065(int o) {
    int a = EA;
    int b = MAXV;
    int c = EA + MAXV;
    use(a); use(b); use(c);
    return o;
}
int s067(o) // @S067:O s067 @S067:D o
    int o;
{
    int n = o; // @S067:X o tok=o#1
    return n + o; // @S067:U:exact:RED/x-read:knr_parameter
}
int s068(int o) {
    int n =
        o + 0;
    use(n);
    return o;
}
int s070(int o) { // @S070:O s070 @S070:D o
    {
        int o = o + 1; // @S070:K
        use(o);
    }
    return o; // @S070:U:killed:PIN/pin:shadow_self_read
}
int s071(int o) { // @S071:O s071
    int n = _Generic(o++, int: 1, default: 0); // @S071:D o tok=o#1
    use(n);
    return o; // @S071:U:exact:PIN/pin:generic_controlling_update
}
int s071b(int o) { // @S071B:O s071b @S071B:D o
    int n = _Generic(o, int: 1, default: 0); // @S071B:X o tok=o#1
    use(n);
    return o; // @S071B:U:exact:RED/x-read:generic_controlling_read
}
int s072(int o) { // @S072:O s072 @S072:D o
    int n = ({ int t = o; t + 1; }); // @S072:X o tok=o#1 guard_main=sameline guard_fixed=exact
    use(n);
    return o; // @S072:U:exact:RED/x-read:statement_expression
}
int s073(int n) { // @S073:O s073 @S073:D n @S073B:O s073
    int *p = malloc(sizeof *p * n); // @S073:X n#1 @S073B:D p tok=*p#1
    int *q = malloc(sizeof(*q));
    usep(p); usep(q); // @S073B:U:sameline:PIN/pin:self_reference_sizeof_deref
    use(n); // @S073:U:exact:RED/x-read:malloc_size_operand
    return 0;
}
int s074(int o) { // @S074:O s074 @S074:D o @S074B:O s074 @S074B:D o
#ifdef FOO
    int n = o; // @S074:X o tok=o#1 guard=cfg_incomplete
#else
    int n = o + 1; // @S074B:X o#1 guard=cfg_incomplete
#endif
    use(n);
    return o; // @S074:U:exact:RED/x-read:preprocessor_first main=exact @S074B:U:exact:RED/x-read:preprocessor_second main=exact
}
int s066(int o) { // @S066:O s066
    fn_t a = handler; // @S066:D handler tok=a#1
    fn_t b = handler; // @S066:U:sameline:PIN/pin:function_designator_twin
    usef(a); usef(b);
    usef(handler);
    return o;
}
int gv = 3;
int *hp = &gv;
int *arr2[2] = { &gv, 0 };
