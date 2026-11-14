void use(unsigned long);
void f(unsigned long addr, unsigned v) { // @P05:O f
    addr = addr + 4; // @P05:D addr tok=addr#1
    *(volatile unsigned *)addr = v; // @P05:X addr#1
    use(addr); // @P05:U:exact:RED/x-read:deref_volatile_cast_scalar_address_store_has_no_def
}
