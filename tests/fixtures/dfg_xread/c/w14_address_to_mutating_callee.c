int set(int *p) { *p = 9; return 0; }
int f(void) { // @W014:O f
    int o = 1; // @W014:D o
    int n = set(&o); // @W014:X o#1
    return o + n; // @W014:U:exact:RED/x-read:address_to_mutating_callee_out_of_model_s11
}
