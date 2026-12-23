// Package lib: the path ends in dep/v2, the clause is lib.
package lib

type A struct{}

func (A) M() [1]byte { return [1]byte{} }

func Build() A { return A{} }
