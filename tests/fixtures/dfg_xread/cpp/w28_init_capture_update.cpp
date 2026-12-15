int f(int o) { // @W028:O f @W028:D o
    auto l = [x = o++]() { return x; }; // @W028:K
    return o + l(); // @W028:U:killed:GREEN/guard:init_capture_evaluated_update_stays_a_def
}
