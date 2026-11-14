int f(int o) { // @W011:O f @W011:D o
    int n = (o = 2) + o; // @W011:K
    return n + o; // @W011:U:killed:GREEN/guard:nested_assignment_then_read_own_def_kills
}
