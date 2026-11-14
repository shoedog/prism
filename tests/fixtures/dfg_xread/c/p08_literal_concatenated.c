void use(const char *);
void usei(int);
void f(int o) { // @P08:O f @P08:D o
    const char *m = "x y" "o"; // @P08:N o tok=o#1
    usei(o); // @P08:U:exact:RED/x-read:literal_concatenation
    use(m);
}
