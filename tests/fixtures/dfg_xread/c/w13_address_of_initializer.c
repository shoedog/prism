int f(void) {
    int o = 1; // @W013:D o
    int *p = &o; // @W013:X o tok=o#1
    *p = 9;
    return o; // @W013:U:exact:RED/x-read:address_of_initializer_alias_residual_s11
}
