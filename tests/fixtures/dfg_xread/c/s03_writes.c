void use(int);
void usep(const char *);
int *g43(int x);
int **g43p(int *y);
struct S36 { int f; };
struct S37 { int arr[4]; };
int s025(const char *p, int o) { // @S025:O s025
    int c = *p++;
    int a = 0, d = *p++; // @S025:D p tok=p#1
    use(c); use(d); use(a); use(o);
    usep(p); // @S025:U:exact:RED/missing-def:later_declarator_update_deref
    return 0;
}
int s027(const char *p, int o) { // @S027:O s027
    int c = *p++; // @S027:D p tok=p#1
    int a = 0, d = *p++; // @S027:U:exact:GREEN/guard:update_deref_first_declarator
    use(c); use(d); use(a); use(o);
    return 0;
}
int s030(int o) { // @S030:O s030 @S030:D o
    int x;
    int y = x = o; // @S030:X o tok=o#1 @S030B:D x tok=x#1
    use(x); // @S030B:U:exact:GREEN/guard:chained_assignment_target
    use(y);
    return o; // @S030:U:exact:RED/x-read:chained_assignment_value
}
int s036(struct S36 *arr, int i, int v) { // @S036:O s036 @S036:D i
    arr[i].f = v; // @S036:R i#1
    use(i); // @S036:U:exact:GREEN/guard:subscript_in_field_store
    return v;
}
int s037(struct S37 *p, int i, int v) { // @S037:O s037 @S037:D i
    p->arr[i] = v; // @S037:R i#1
    use(i); // @S037:U:exact:GREEN/guard:field_in_subscript_store
    return v;
}
void use2(unsigned *);
int s042(unsigned *base, int off, int v) { // @S042:O s042 @S042:D off @S042B:O s042 @S042B:D base
    *(unsigned *)((char *)base + off) = v; // @S042:X off#1 @S042B:K
    use2(base); // @S042B:U:killed:PIN/pin:deref_target_cast_pointer_base
    use(off); // @S042:U:exact:RED/x-read:deref_target_cast_offset
    return v;
}
int s043(int x) { // @S043:O s043 @S043:D x @S043C:O s043
    *g43(x) = 1; // @S043:K @S043C:D x tok=x#1
    use(x); // @S043:U:killed:PIN/pin:deref_target_call_int_argument_s11 @S043C:U:exact:PIN/pin:deref_target_call_int_argument_def_stays_s11
    return x;
}
int s043b(int *y) { // @S043B:O s043b @S043B:D y
    *g43p(y) = 0; // @S043B:K
    use(*y); // @S043B:U:killed:PIN/pin:deref_target_call_pointer_argument
    return 0;
}
