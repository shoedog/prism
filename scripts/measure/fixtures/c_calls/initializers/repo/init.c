typedef void (*handler)(void);
static void a(void) {}
static void b(void) {}
static void c(void) {}
static void d(void) {}
static void e(void) {}
static void f(void) {}
static void g(void) {}
static void h(void) {}
union either { handler left; handler right; };
struct wrap { union either u; handler after; };
struct one { handler only; };
struct in2 { handler x; handler y; };
struct outer { struct in2 in; handler z; };
struct holder { struct one *p; handler beside; };
struct table { handler slot[4]; handler tail; };
struct rows { struct in2 row[3]; };
struct gap { int first; int : 4; handler cb; };
void run(struct in2 whole) {
    struct wrap unions = { a, b };
    struct one excess = { c, d };
    struct outer popped = { .in.y = e, f };
    struct outer literal = { (struct in2){ g }, h };
    struct holder pointed = { &(struct one){ a }, b };
    struct outer empty = { { }, c };
    struct outer braced = { { d, e }, { f } };
    struct outer copied = { whole, g };
    struct table ranged = { .slot = { [0 ... 2] = h, a }, .tail = b };
    struct rows spread = { .row = { [0 ... 1].y = c, [2] = { d } } };
    struct gap gapped = { 1, e };
    struct table past = { .tail = f, g, .slot = { h } };
}
