//go:build production

package app

import "example.test/tv1/lib"

func TV02() [1]byte { return lib.F() }
