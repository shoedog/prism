struct OI {
    int *p;
    int &operator*() { return *p; }
    OI &operator++() { ++p; return *this; }
    OI operator++(int) { OI t = *this; ++p; return t; }
};
int out_iter_f(int o) {
    int buf[4] = {0};
    OI it{buf};
    int *q = buf;
    *it++ = o;
    *q++ = o;
    *++it = o;
    int k = (*it++ = o);
    return buf[0] + k + *q;
}
