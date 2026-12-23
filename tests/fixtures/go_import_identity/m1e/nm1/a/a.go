package a

import (
	"example.test/nm1/b"
	"example.test/nm1/deep/x/b"
	ext "example.org/elsewhere/b"
)

func NM11() string { return b.F() }

func NM12() string { return xb.F() }

func NM13() string { return ext.F() }
