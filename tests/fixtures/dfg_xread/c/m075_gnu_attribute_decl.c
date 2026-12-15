void use(int);
void f(int o) {
    int n __attribute__((unused)) = o;
    use(n);
}
