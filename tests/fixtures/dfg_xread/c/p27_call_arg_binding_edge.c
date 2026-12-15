void use(int);
int g1(int x) { return x + 1; }
void f(int o) { // @P27:O f @P27:D o
    int n = g1(o); // @P27:X o#1
    use(o); // @P27:U:exact:RED/x-read:call_argument_with_use_to_def_binding_edge
    int m;
    m = g1(o);
    use(m + n);
}
