void use(int);
struct S17 { int f; int g; };
int g76;
int s005(int o) { // @S005:O s005 @S005:D o
    int n = (use(o), 1); // @S005:X o#1
    return o + n; // @S005:U:exact:RED/x-read:comma_call_argument
}
int s009(int o) { // @S009:O s009 @S009:D o
    int t = -o; // @S009:X o#1
    return o + t; // @S009:U:exact:RED/x-read:unary_operand
}
int s047(int o) { // @S047:O s047 @S047:D o @S047B:O s047 @S047B:D o
    int n = o; // @S047:X o tok=o#1 @S047B:K
    int m = o; // @S047B:X o tok=o#1 guard_main=killed guard_fixed=exact
    return o + n + m; // @S047:U:exact:RED/x-read:consecutive_first @S047B:U:exact:RED/x-read:consecutive_second main=killed
}
int s069(int *p, int o) { // @S069:O s069 @S069:D p
    int n = *p; // @S069:X p tok=*p#1
    return n + o + *p; // @S069:U:exact:RED/x-read:deref_read_initializer
}
int s076(void) { // @S076:O s076
    static int cnt = 0; // @S076:D cnt
    int n = g76;
    use(cnt); // @S076:U:exact:GREEN/guard:static_local_declarator
    return n + g76;
}
int s017(int o, struct S17 s) { // @S017:O s017 @S017:D o
    int n = s.f + o; // @S017:R o#1
    return n + o; // @S017:U:exact:GREEN/guard:field_masked_operand
}
int s019(int o, int *arr) { // @S019:O s019 @S019:D o
    int b = arr[0] + o; // @S019:R o#1
    return b + o; // @S019:U:exact:GREEN/guard:subscript_masked_operand
}
int s014(void) { // @S014:O s014
    int o = 1; // @S014:D o
    const char *m = "x o"; // @S014:N o#1
    return o + *m; // @S014:U:exact:GREEN/control:string_multitoken
}
