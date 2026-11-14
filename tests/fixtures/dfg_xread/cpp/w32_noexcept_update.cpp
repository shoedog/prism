int f(int o) { // @W032:O f @W032:D o
    bool b = noexcept(o = 2) && noexcept(o++); // @W032:K
    return o + b; // @W032:U:killed:PIN/pin:noexcept_assignment_def_stays_update_removed_in_spans
}
