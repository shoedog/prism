void use(const char *);
void usei(int);
void f(int o) { // @P10:O f @P10:D o
    const char *m = R"(o)"; // @P10:N o tok=o#1
    usei(o); // @P10:U:exact:RED/x-read:raw_string_literal
    use(m);
}
