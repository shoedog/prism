void use(int);
void f(int o) { // @P12:O f @P12:D o @P12B:O f
    int (*pa)[o]; // @P12:X o#1 @P12B:D pa
    use(o); // @P12:U:exact:RED/x-read:vla_bound_in_parenthesized_declarator
    pa = 0; // @P12B:U:exact:GREEN/guard:declared_name_def_stays
    use(pa != 0);
}
