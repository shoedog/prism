package main
import "fmt"
type fixedStringer struct{ s string }
func (fixedStringer) String() string { return "fixed" }
func f(v fixedStringer) string {
    return fmt.Sprintf("%s", v)
}
func entry() {
    y := acquire() // @SRC
    out := f(y)
    observe(out) // @SINK
}
