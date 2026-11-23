int g_fpt;
int &fpt_get(int) { return g_fpt; }
int fnptr_target_f(int o) {
    int &(*fp)(int) = fpt_get;
    int &(&fr)(int) = fpt_get;
    fp(o) = 1;
    fr(o) = 2;
    (*fp)(o) = 3;
    return g_fpt;
}
