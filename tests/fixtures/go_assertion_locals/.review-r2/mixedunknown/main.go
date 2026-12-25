package main
type I interface{ String() string }
type A struct{}
func (A) String() string { return "A" }
type B struct{}
func (B) String() string { return "B" }
func use() { println(x.String()) }
func main() { use() }
