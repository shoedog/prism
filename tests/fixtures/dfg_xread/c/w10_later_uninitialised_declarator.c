int f(void) { // @W010:O f @W010C:O f
    int a = 1, b; // @W010:D b
    b = 2; // @W010C:D b tok=b#1
    return a + b; // @W010:U:absent:PIN/pin:later_uninitialised_declarator_writes_no_value_s11 @W010C:U:exact:PIN/pin:later_declarator_real_assignment
}
