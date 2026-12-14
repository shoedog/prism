#include "ops.h"
int (*mutate(Tag p))(int p) {
    int o = 1, x = 0, y = 0;
    (o + p ? x : y) = 1;
    int z=o;
    return nullptr;
}
template<class T> int (*generic(T p))(int p) {
    int o = 1, x = 0, y = 0;
    (o + p ? x : y) = 1;
    return nullptr;
}
template int (*generic<Tag>(Tag))(int);
int (*ref(int &v))(int v) {
    int x = 1, y = 2;
    (v ? x : y) = 3;
    return nullptr;
}
int (*enumerated(E e))(int e) {
    int x = 1, y = 2;
    (e ? x : y) = 3;
    return nullptr;
}
int (*decay())(int a,int fun) {
    int x = 1, y = 2;
    (a && fun ? x : y) = 3;
    return nullptr;
}
int (*S::field())(int b) {
    int x = 1, y = 2;
    (b ? x : y) = 3;
    return nullptr;
}
