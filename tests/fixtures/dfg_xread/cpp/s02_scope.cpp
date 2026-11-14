struct K {
    int v;
    void s139(int o);
    void s140(int o);
};
void use(int);
void usek(K *);
int s135(int o, int q) { // @S135:O s135 @S135:D o @S135B:O s135 @S135C:O s135
    int x = 1, y = 2;
    (o ? x : y) = q; // @S135:X o#1 @S135B:D x tok=x#1 @S135C:D y tok=y#1
    use(x); use(y); use(o); // @S135:U:exact:RED/x-read:conditional_target_condition @S135B:U:exact:PIN/pin:conditional_target_branch @S135C:U:exact:PIN/pin:conditional_target_branch
    return q;
}
int s136(int o) { // @S136:O s136 @S136:D o
    if (int n = o; n > 0) { // @S136:X o tok=o#1
        use(n);
    }
    return o; // @S136:U:exact:RED/x-read:if_init_statement
}
int s137(int o) { // @S137:O s137 @S137:D o
    switch (int n = o; n) { // @S137:X o tok=o#1
    case 1: use(n); break;
    default: break;
    }
    return o; // @S137:U:exact:RED/x-read:switch_init_statement
}
void K::s139(int o) { // @S139:O s139 @S139:D o
    int n = this->v + o; // @S139:R o#1
    use(n);
    use(o); // @S139:U:exact:GREEN/guard:this_arrow_field
}
void K::s140(int o) { // @S140:O s140 @S140B:O s140
    K *a = this; // @S140:D a tok=*a#1
    K *b = this; // @S140B:D b tok=*b#1
    usek(a); usek(b); // @S140:U:exact:GREEN/control:this_keyword @S140B:U:exact:GREEN/control:this_keyword
    use(o);
}
