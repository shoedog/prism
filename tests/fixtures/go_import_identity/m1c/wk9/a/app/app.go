package app

import (
	"example.test/dep"
	"example.test/wk9/b/pkg"
)

func WK09d() string { return dep.F() }

func WK09() string { return pkg.F() }
