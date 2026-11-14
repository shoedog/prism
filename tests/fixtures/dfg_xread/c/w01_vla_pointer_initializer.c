int f(int o) { // @W001:O f @W001:D o
    int (*p)[o] = 0; // @W001:X o#1
    return o + (p == 0); // @W001:U:exact:RED/x-read:vla_bound_in_parenthesized_declarator_with_initializer
}
