#include <compare>
int f(int o, int p, int q) {
    int x = 1, y = 2;
    ((o <=> p) == 0 ? x : y) = q;
    return x + y;
}
