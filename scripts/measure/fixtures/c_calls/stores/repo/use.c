typedef void (*handler)(void);
struct ops { handler cb; handler quit; handler off; int n; };
struct pair { int id; handler table[2]; struct ops nested; };
static void f(void) {}
static void g(void) {}
static void h(void) {}
static void later(void) {}
struct one { handler go; handler mixed; handler pick; struct { handler inner; }; };
struct ops designated = { .cb = f };
struct pair positional = { 1, { g, h }, { g } };
struct pair chain = { .nested.quit = h, g };
struct pair many[] = { [1] = { .id = 2, .table = { [1] = f } }, 3, g };
struct one sole = { f };
struct one deep = { .inner = h };
void run(struct ops *p, handler other, struct one *r) {
  if (p->quit == f) {}
  p->quit = g;
  p->cb = other;
  p->cb = 0;
  p->off = (handler)0;
  r->mixed = f;
  r->mixed = other;
  r->pick = p ? g : &h;
#ifdef NOT_THIS_BUILD
  p->off = later;
#endif
}
void call(struct ops *p, struct pair *q, struct one *r) {
  p->cb();
  (*p->quit)();
  p->off();
  q->table[0]();
  r->go();
  r->mixed();
}
