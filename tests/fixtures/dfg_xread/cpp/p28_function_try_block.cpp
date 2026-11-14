void use(int);
void f(int o) try { // @P28:O f @P28:D o @P28B:O f @P28B:D o
    int n = o + 0; // @P28:X o#1 @P28B:X o#1
    use(o); // @P28:U:exact:RED/x-read:function_try_block_body
    use(n);
} catch (...) {
    use(o); // @P28B:U:exact:RED/x-read:function_try_block_handler
}
