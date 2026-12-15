template<class... T> int f(T... o) {
    int n = (0 + ... + o);
    return n + (0 + ... + o);
}
