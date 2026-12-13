int& at(int);
void f() {
    at(({
        int c=1, x=0, y=0;
        (c ? x : y)=1;
        x;
    }))=2;
}
void g() {
    const int& r=({
        int c=1,x=0,y=0;
        (c ? x : y)=1;
        x;
    });
}
void block() { { int c=1,x=0,y=0; (c ? x : y)=1; } }
