package main

type Target interface { Check(struct{ N int }); Code() }
type A struct{}
func (A) Check(struct{ N int }) {  }
func (A) Code() {}
func local(v any) { x := v.(Target); x.Code() }
func localMethod(v any) { x := v.(Target); x.Check(struct{ N int }{}) }
func direct(v any) { v.(Target).Code() }
func directMethod(v any) { v.(Target).Check(struct{ N int }{}) }
func main() { local(A{}); direct(A{}); localMethod(A{}); directMethod(A{}) }
