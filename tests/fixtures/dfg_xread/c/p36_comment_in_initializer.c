void use(int);
void f(int o) { // @P36:O f @P36:D o
    int n = /* p->x */ o + 0;
    use(o); // @P36:U:exact:GREEN/control:comment_text_route_has_no_def
    use(n);
}
