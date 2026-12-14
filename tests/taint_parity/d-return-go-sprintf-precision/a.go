package main
import "fmt"
func f(v string) string {
    return fmt.Sprintf("%.*s", limit(), v)
}
func entry() {
    y := acquire() // @SRC
    out := f(y)
    observe(out) // @SINK
}
