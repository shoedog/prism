void use(int);
void f(int o) { // @P18:O f @P18B:O f @P18B:D o
    int n [[maybe_unused]] = o + 0; // @P18:D n tok=n#1 @P18B:R o#1
    use(n); // @P18:U:exact:RED/missing-def:attributed_declarator_name
    use(o); // @P18B:U:exact:GREEN/guard:attributed_declarator_read_has_no_def
}
