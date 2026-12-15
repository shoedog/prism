int gv = 3;
int *hp = &gv;
int sz = sizeof(gv);
int arr[2] = { 5, 1 };
void f(void) { (void)hp; (void)sz; (void)arr; }
