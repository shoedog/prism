package main
func f(v string) string {
    return "ls " + v
}
func entry() {
    y := acquire() // @SRC
    out := f(y)
    observe(out) // @SINK
}
