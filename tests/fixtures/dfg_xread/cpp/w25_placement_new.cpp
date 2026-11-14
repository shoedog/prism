#include <new>
void use(int);
void f(void *mem, int o) { // @W025:O f @W025:D o @W025B:O f @W025B:D mem
    int *p = new (mem) int(o); // @W025:X o#1 @W025B:X mem#1
    use(o); // @W025:U:exact:RED/x-read:placement_new_construction_operand
    (void)mem; // @W025B:U:exact:RED/x-read:placement_new_storage_operand
    (void)p;
}
