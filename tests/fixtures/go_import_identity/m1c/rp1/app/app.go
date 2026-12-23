package app

import (
	"example.test/dep"
	"example.test/dep2"
	"example.test/rp1/lib"
)

func RP01() string { return dep.F() }

func RP02() string { return dep2.F() }

func RP04() string { return lib.F() }
