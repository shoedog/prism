// Package nw declares a package-level function named `new`: the builtin is hidden in this package.
package nw

import "example.com/m1d/lib"

var tv = &lib.T{}

func new(v *lib.T) *lib.U { return &lib.U{} }

type dcNW struct{}

func (dcNW) M(s string) string { return "nw.dcNW.M" }

// NW01: the user function's declared result.
func NW01() string { x := new(tv); return x.M("a") }
