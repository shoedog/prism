int f(int o) { // @W038:O f
    for (int i = 0, j = o++; i < j; ++i) { // @W038:D o
        if (i == 1) break;
    }
    return o; // @W038:U:exact:RED/missing-def:for_init_later_declarator_update
}
