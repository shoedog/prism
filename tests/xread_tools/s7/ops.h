struct Tag {};
inline bool operator+(int &o, Tag) { o = 0; return true; }
enum E { Y, N };
extern int a[4];
extern int fun();
struct S {
  unsigned b:1;
  int (*field())(int b);
};
