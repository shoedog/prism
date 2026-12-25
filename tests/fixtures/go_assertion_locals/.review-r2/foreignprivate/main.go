package main
import "example.org/foreignprivate/foreign"
type Deep struct{}
func (Deep) m() { println("Deep.m") }
type Carrier struct{ Deep }
type Wrap struct{ foreign.E; Carrier }
func local(v any) { x, _ := v.(Wrap); x.m() }
func direct(v any) { v.(Wrap).m() }
func main() { local(Wrap{}); direct(Wrap{}) }
