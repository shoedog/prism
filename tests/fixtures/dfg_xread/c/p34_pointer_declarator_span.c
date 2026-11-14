void use(int *);
void f(int *o) { // @P34:O f @P34:D o @P34B:O f @P34B:D o
    int *u = 0;
    use(o); // @P34:U:exact:GREEN/guard:declarator_span_keeps_binding_write
    u = o; // @P34B:U:exact:GREEN/guard:declarator_span_keeps_binding_write
    use(u);
}
