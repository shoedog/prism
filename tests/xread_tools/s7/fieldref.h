using Ref = int&;
extern int ext;
#define FIELD Ref
#ifndef NO_DROP
#define HEADER(...) other()
#endif
