int f(int o) { // @W024:O f @W024:D o
    for (int u = o; u < 3;) { // @W024:X o tok=o#1
        u = 2; // @W024:K
        return o + u; // @W024:U:killed:RED/x-read:for_init_target_twin_keeps_a_kill
    }
    return o;
}
