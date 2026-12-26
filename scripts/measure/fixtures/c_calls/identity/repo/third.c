static void release(char *p) { (void)p; }
void keep(char *p) { release(p); }
