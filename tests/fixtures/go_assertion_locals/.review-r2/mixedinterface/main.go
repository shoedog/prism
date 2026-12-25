package main
type I interface{ M() string }
type A struct{}
func (A) M() string { return "A" }
type B struct{}
func (B) M() string { return "B" }
func use() { println(x.M()) }
func main() { use() }
