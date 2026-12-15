#include <mutex>
void use(int);
void use2(std::mutex &);
struct T { T(int, int) {} };
void f1(int o) { // @P29:O f1 @P29:D o
    T t(o, 1); // @P29:X o#1
    use(o); // @P29:U:exact:RED/x-read:direct_init_argument_list
    (void)t;
}
void f2(int o) { // @P29B:O f2 @P29B:D o
    T u(o, o); // @P29B:N o#1
    use(o); // @P29B:U:exact:RED/x-read:direct_init_vexing_parse_n_only_833
    (void)u;
}
void f3() { // @P29C:O f3
    std::mutex mtx; // @P29C:D mtx
    std::lock_guard<std::mutex> lock(mtx); // @P29C:N mtx#1
    use2(mtx); // @P29C:U:exact:RED/x-read:lock_guard_vexing_parse_n_only_833
}
