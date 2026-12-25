package main
import "fmt"
type Target interface { fmt.Stringer; Code() }
type A struct{}
func (A) String() string { return "" }
func (A) Code() {}
func local(v any) { x := v.(Target); x.Code() }
func localMethod(v any) { x := v.(Target); x.String() }
func direct(v any) { v.(Target).Code() }
func directMethod(v any) { v.(Target).String() }
func main() { local(A{}); direct(A{}); localMethod(A{}); directMethod(A{}) }
