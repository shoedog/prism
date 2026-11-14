void use(int);
void f(int o) { // @P31:O f @P31:D o
    int n = ({ o++; o; }); // @P31:K
    use(o); // @P31:U:killed:GREEN/guard:statement_expression_update_stays_a_def
    use(n);
}
