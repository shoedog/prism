void use(const char *);
void usei(int);
void f(int o) { // @P07:O f @P07:D o
    const char *m = "bad\no"; // @P07:N o tok=no#1
    usei(o); // @P07:U:exact:RED/x-read:literal_after_escape
    use(m);
}
