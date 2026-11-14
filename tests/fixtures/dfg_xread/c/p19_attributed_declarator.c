void use(int);
void f(int o) { // @P19:O f @P19B:O f @P19B:D o
    int n [[maybe_unused]] = o + 0; // @P19:D n tok=n#1 @P19B:R o#1
    use(n); // @P19:U:exact:RED/missing-def:attributed_declarator_name
    use(o); // @P19B:U:exact:GREEN/guard:attributed_declarator_read_has_no_def
}
