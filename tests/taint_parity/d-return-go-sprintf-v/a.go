package main
import "fmt"
func f(v string) string {
    return fmt.Sprintf("ls %v", v)
}
func entry() {
    y := acquire() // @SRC
    out := f(y)
    observe(out) // @SINK
}
