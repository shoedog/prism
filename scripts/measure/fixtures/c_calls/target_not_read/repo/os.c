int linux_only(void) { return 0; }
#ifdef OTHER_OS
int f(void) { return 2; }
#endif
