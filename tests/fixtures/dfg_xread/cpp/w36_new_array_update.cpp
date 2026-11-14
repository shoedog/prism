int f() {
    int o = 1; // @W036:D o
    int *p = new int[o++]; // @W036:K
    delete[] p;
    return o; // @W036:U:killed:GREEN/guard:new_array_evaluated_update_stays_a_def
}
