void use(int);
void useptr(int *);
int (*pick(int x))(int);
struct S59 { int f; int g; };
int s008(int o) { // @S008:O s008 @S008:D o
    int *const u = &o + 0; // @S008:X o#1 @S008B:D u
    useptr(u); // @S008B:U:exact:GREEN/control:const_qualified_declarator
    return o; // @S008:U:exact:RED/x-read:address_of_operand
}
int s012(int o) { // @S012:O s012 @S012:D o
    int (*fp)(int) = pick(o); // @S012:X o#1 @S012B:D fp tok=*fp#1
    return fp(o) + o; // @S012:U:exact:RED/x-read:fnptr_declarator_call @S012B:U:exact:GREEN/control:fnptr_declarator
}
int s021(int o) { // @S021:O s021 @S021:D o
    int h(int o); // @S021:N o#1
    use(o);
    return o; // @S021:U:exact:RED/x-read:prototype_parameter_name
}
int s059(int o) { // @S059:O s059 @S059:D o
    struct S59 s = { o, 1 }; // @S059:X o#1
    return s.f + o; // @S059:U:exact:RED/x-read:struct_brace_element
}
int s060(int o) { // @S060:O s060 @S060:D o
    struct S60 { int fld; } s = { o }; // @S060:X o#1
    return s.fld + o; // @S060:U:exact:RED/x-read:struct_body_brace
}
int s061(int o) { // @S061:O s061 @S061:D o
    int a[2] = { o, 1 }; // @S061:R o#1
    return a[0] + o; // @S061:U:exact:GREEN/guard:array_brace_masked
}
int s062(int o, int q) { // @S062:O s062 @S062:D o @S062B:O s062 @S062B:D q
    int *a[2] = { &o, &q }; // @S062:X o#1 @S062B:X q#1
    useptr(a[0]);
    return o + q; // @S062:U:exact:RED/x-read:array_of_pointers_brace @S062B:U:exact:RED/x-read:array_of_pointers_brace
}
int s034(int o, int q) { // @S034:O s034 @S034:D o @S034B:O s034 @S034B:D q
    for (int i = o, j = q; i < j; i++) { // @S034:X o tok=o#1 @S034B:R q#1
        use(i);
    }
    return o + q; // @S034:U:exact:RED/x-read:for_first_declarator @S034B:U:exact:GREEN/guard:for_later_declarator
}
