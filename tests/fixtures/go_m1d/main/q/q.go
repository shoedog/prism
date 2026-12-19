// Package q: a type of ANOTHER package that is embedded by app.PT (a qualified embed).
package q

type Q struct{}

func (Q) M(s string) string { return "q.Q.M" }
