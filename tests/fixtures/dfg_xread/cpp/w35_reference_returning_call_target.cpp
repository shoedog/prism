int& at(int);
int f(int o) { // @W035:O f @W035:D at @W035B:O f @W035B:D o
    at(o) = 1; // @W035:N at#1 @W035B:K
    return o + at(o); // @W035:U:absent:RED/x-read:call_shaped_target_callee_name_s11 main=absent @W035B:U:killed:PIN/pin:call_shaped_target_argument_stays_s11
}
