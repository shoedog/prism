#include <string>
template <class F> void run(F fn) { fn(); }
template <class T> T idt(T x) { return x; }
struct P { int a; int b; };
struct H { P get(); };
namespace N { extern int k; }
void use(int);
void usep(int *);
void usepp(P &);
void uses(const std::string &);
int s114(int o) { // @S114:O s114 @S114:D o
    int *p = new int[o]; // @S114:X o#1
    usep(p);
    use(o); // @S114:U:exact:RED/x-read:new_array_size
    return 0;
}
int s120(int o, int q) { // @S120:O s120 @S120:D o @S120B:O s120 @S120B:D q
    run([&]() { int z = q + o; (void)z; }); // @S120:X o#1 guard=cfg_incomplete @S120B:X q#1 guard=cfg_incomplete
    use(o); // @S120:U:exact:RED/x-read:lambda_body_call_argument
    return q; // @S120B:U:exact:RED/x-read:lambda_body_call_argument
}
int s121(int o, int q) { // @S121:O s121 @S121:D o @S121B:O s121 @S121B:D q
    int n = [&](int x) { return x + o; }(q); // @S121:X o#1 guard=cfg_incomplete @S121B:X q#1
    use(n);
    use(o); // @S121:U:exact:RED/x-read:lambda_iife_body_read
    return q; // @S121B:U:exact:RED/x-read:lambda_iife_argument
}
int s125(P &pr, int o) { // @S125:O s125 @S125:D pr
    auto &[a, b] = pr; // @S125:X pr tok=pr#1
    use(a);
    usepp(pr); // @S125:U:exact:RED/x-read:structured_binding_reference
    return b + o;
}
int s126(H &h, int o) { // @S126:O s126 @S126B:O s126
    auto [a, b] = h.get(); // @S126:D a tok=a#1 @S126B:D b tok=b#1
    use(a); // @S126:U:exact:GREEN/control:structured_binding_dot_initializer
    use(b); // @S126B:U:exact:GREEN/control:structured_binding_dot_initializer
    return o;
}
int s130(int o) { // @S130:O s130 @S130:D o @S130B:O s130 @S130B:D o
    decltype(o) m = o; // @S130:X o tok=o#2 @S130B:N o#1 @S130B:U:exact:GREEN/control:decltype_operand
    use(m);
    return o; // @S130:U:exact:RED/x-read:decltype_initializer
}
template <class T> T s131(T o) { // @S131:O s131 @S131:D o
    T n = o; // @S131:X o tok=o#1
    use(0);
    return o; // @S131:U:exact:RED/x-read:template_owner
}
int s132(int o, double d) { // @S132:O s132 @S132:D o @S132B:O s132 @S132B:D d
    int n = static_cast<int>(o); // @S132:X o#1
    int m = static_cast<int>(d); // @S132B:X d#1
    use(n); use(m);
    use((int)d); // @S132B:U:exact:RED/x-read:named_cast_operand
    return o; // @S132:U:exact:RED/x-read:named_cast_operand
}
int s133(int o) { // @S133:O s133 @S133:D o
    int n = idt<int>(o); // @S133:X o#1
    use(n); use(o); // @S133:U:exact:RED/x-read:template_call_argument
    return o;
}
int s134(int o) { // @S134:O s134 @S134:D o
    std::string s = std::to_string(o); // @S134:X o#1
    uses(s);
    uses(std::to_string(o)); // @S134:U:exact:RED/x-read:qualified_callee_argument
    return o;
}
int s138(int o) { // @S138:O s138 @S138:D o
    int n = N::k + o; // @S138:X o#1
    use(n);
    use(N::k);
    return o; // @S138:U:exact:RED/x-read:qualified_variable_operand
}
