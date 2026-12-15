#define STEP(x) (++(x))
int f(int o) { // @W016:O f @W016:D o
    int n = STEP(o); // @W016:X o#1
    return n + o; // @W016:U:exact:RED/x-read:macro_hidden_update_out_of_model_s11
}
