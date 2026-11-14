int f(int o) { // @W023:O f @W023:D o
    int a = 0, u = o;
    int n = o; // @W023:X o tok=o#1
    u = 2; // @W023:K
    return o + u + n + a; // @W023:U:killed:RED/x-read:later_declarator_target_twin_keeps_a_kill
}
