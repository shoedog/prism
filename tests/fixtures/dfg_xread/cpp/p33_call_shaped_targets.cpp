#include <tuple>
void use(int);
int &ref(int &x) { return x; }
void f(int v) { // @P33:O f @P33B:O f @P33C:O f
    std::tuple<int, int> t{1, 2}; // @P33B:D t @P33C:D get
    int o = 0; // @P33:D o
    std::get<0>(t) = v; // @P33B:K @P33C:N get#1
    ref(o) = 5; // @P33:K
    use(std::get<0>(t)); // @P33B:U:killed:PIN/pin:call_shaped_target_argument_stays_s11 @P33C:U:absent:RED/x-read:call_shaped_target_callee_name_s11 main=absent
    use(o); // @P33:U:killed:PIN/pin:call_shaped_target_argument_stays_s11
}
