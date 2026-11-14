int f(int o) { // @W005:O f @W005:D o
    int *p = (int[]){o++}; // @W005:K
    return o + *p; // @W005:U:killed:GREEN/guard:compound_literal_evaluated_update_stays_a_def
}
