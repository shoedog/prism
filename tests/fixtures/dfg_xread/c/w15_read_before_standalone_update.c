int f(void) { // @W015:O f @W015B:O f
    int o = 1; // @W015:D o @W015B:D o
    int n = o; // @W015:K @W015B:U:sameline:PIN/pin:declared_name_twin_same_line_with_the_read
    o++;
    return o + n; // @W015:U:killed:PIN/pin:declared_name_twin_keeps_the_kill_x_read_hidden_g24
}
