void use(const char *);
void usei(int);
void f(int o) { // @P09:O f @P09:D o
    const char *m = " o "; // @P09:N o tok=o#1
    usei(o); // @P09:U:exact:RED/x-read:literal_padded_span_overlap_s11
    use(m);
}
