int f(int o,int x,int y) {
    (o ? x : y) = sizeof(u8"o x y") + sizeof(LR"tag(o x y)tag") + U'o' /* x o */ + 1'234 + 1e+2;
    return x;
}
