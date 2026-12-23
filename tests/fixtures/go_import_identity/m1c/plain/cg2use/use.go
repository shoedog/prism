//go:build !cgo

package cg2use

import "example.test/plain/cg2"

func CG02() [2]byte { return cg2.F() }
