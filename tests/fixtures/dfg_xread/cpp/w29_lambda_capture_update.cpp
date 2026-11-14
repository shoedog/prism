int f(int o) { // @W029:O f @W029:D o
    auto l = [&o]() { o++; }; // @W029:K
    l();
    return o; // @W029:U:killed:GREEN/guard:lambda_body_update_stays_a_def_s11
}
