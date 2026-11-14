int f(int o) { // @W034:O f @W034:D o
    struct L { unsigned v : 3; };
    L x{};
    return o; // @W034:U:exact:PIN/pin:local_type_members_inv4
}
