package main
import "fmt"
func f(v string) string {
    return fmt.Sprintf("%q", v)
}
func entry() {
    y := acquire() // @SRC
    out := f(y)
    observe(out) // @SINK
}
