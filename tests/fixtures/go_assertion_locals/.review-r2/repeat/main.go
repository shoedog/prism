package main
type First interface{ Close() error }
type Target interface { First; Close() error; Code() }
type A struct{}
func (A) Close() error { return nil }
func (A) Code() {}
func local(v any) { x := v.(Target); x.Code() }
func localMethod(v any) { x := v.(Target); x.Close() }
func direct(v any) { v.(Target).Code() }
func directMethod(v any) { v.(Target).Close() }
func main() { local(A{}); direct(A{}); localMethod(A{}); directMethod(A{}) }
