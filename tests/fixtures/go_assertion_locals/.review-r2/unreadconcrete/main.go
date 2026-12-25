package main
import "io"
type E struct{}
func (E) M() { println("E.M") }
type Other struct{}
func (Other) M() { panic("Other.M") }
type Outer struct{ E; io.Closer }
func local(v any) { x, _ := v.(Outer); x.M() }
func direct(v any) { v.(Outer).M() }
func main() { local(Outer{}); direct(Outer{}) }
