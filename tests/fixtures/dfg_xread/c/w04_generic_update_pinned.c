int f(int o) { // @W004:O f @W004:D o
    int n = _Generic(o, int: 1, default: o++); // @W004:K
    return n + o; // @W004:U:killed:PIN/pin:generic_unselected_update_def_stays_g25
}
