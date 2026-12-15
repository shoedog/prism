#include "hidden.h"
int (*glob())(int o) {
    int x = 1, y = 2;
    (o ? x : y) = 3;
    return nullptr;
}
int (*arms())(int x, int y) {
    int c = 1;
    (c ? x : y) = 3;
    return nullptr;
}
int (*param(HB o))(int o) {
    int x = 1, y = 2;
    (o ? x : y) = 3;
    return nullptr;
}
int ctrl(int o) {
    int x = 1, y = 2;
    (o ? x : y) = 3;
    return x;
}
