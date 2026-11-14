template <int N> int get() { return N; }
void use(int);
void f() { // @P20:O f
    constexpr int K = 1; // @P20:D K
    int n = get<K>(); // @P20:N K#1
    use(K); // @P20:U:exact:RED/x-read:template_argument_constant
    use(n);
}
