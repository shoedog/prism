void use(int);
int bump(int &x) { return ++x; }
void f() { // @P25:O f
    int o = 1; // @P25:D o
    int n = bump(o); // @P25:X o#1
    use(o); // @P25:U:exact:RED/x-read:out_of_model_call_write_s11
    use(n);
}
