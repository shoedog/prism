struct HB { explicit operator bool() { ++n; return true; } int n; };
struct HK { HK &operator=(int); };
extern HB o;
extern HK x,y;
