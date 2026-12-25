package main

type Target interface { error; Code() }
type A struct{}
func (A) Error() string { return "" }
func (A) Code() {}
func local(v any) { x := v.(Target); x.Code() }
func localMethod(v any) { x := v.(Target); x.Error() }
func direct(v any) { v.(Target).Code() }
func directMethod(v any) { v.(Target).Error() }
func main() { local(A{}); direct(A{}); localMethod(A{}); directMethod(A{}) }
