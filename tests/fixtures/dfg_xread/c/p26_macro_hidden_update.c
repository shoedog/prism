#define NEXT(p) (*(p)++)
void use(int);
void f(const char *p) { // @P26:O f @P26:D p
    int c = NEXT(p); // @P26:X p#1
    use(*p); // @P26:U:exact:RED/x-read:macro_hidden_update_out_of_model_call_write_s11
    use(c);
}
