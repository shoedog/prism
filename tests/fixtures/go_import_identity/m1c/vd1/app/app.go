package app

import (
	"example.test/dep"
	"example.test/ext"
	"example.test/vd1/lib"
)

func VD01() string { return dep.F() }

func VD02() string { return ext.F() }

func VD03() string { return lib.F() }
