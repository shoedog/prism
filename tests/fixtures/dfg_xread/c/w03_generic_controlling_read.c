int f(int o) { // @W003:O f @W003:D o
    int n = _Generic(o, int: o, default: 0); // @W003:X o#1 guard_main=sameline guard_fixed=exact
    return n + o; // @W003:U:exact:RED/x-read:generic_controlling_operand_and_association_value
}
