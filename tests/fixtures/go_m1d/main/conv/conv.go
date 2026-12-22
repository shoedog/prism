// Package conv: a type, a function and a function-valued variable under import-qualified names.
package conv

type Num int

func (n Num) String() string { return "conv.Num.String" }

func Fn(n int) int { return n + 1 }

var Hook = func(n int) int { return n + 2 }
