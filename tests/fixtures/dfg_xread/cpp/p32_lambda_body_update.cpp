template <class F> void run(F fn) { fn(); }
void use(int);
void f(int o) { // @P32:O f @P32:D o
    auto l = [&]() { o++; }; // @P32:K
    use(o); // @P32:U:killed:GREEN/guard:lambda_body_update_stays_a_def_s11
    l();
    run([&]() { o++; });
    use(o);
}
