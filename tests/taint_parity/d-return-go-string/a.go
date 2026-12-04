package main
func f(v string) string {
    return string(v)
}
func entry() {
    y := acquire() // @SRC
    out := f(y)
    observe(out) // @SINK
}
