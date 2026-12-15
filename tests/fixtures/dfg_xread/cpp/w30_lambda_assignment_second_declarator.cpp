#include <functional>
int f(int o) { // @W030:O f @W030:D o
    std::function<int()> a = []() { return 0; }, // @W030:K
        b = [&o]() { o = 2; return o; };
    return a() + b() + o; // @W030:U:killed:GREEN/guard:lambda_assignment_stays_a_def_s11
}
