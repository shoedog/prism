package lib_test

import "example.test/tv1/lib"

func TV01() int { return len(lib.F()) }

func TV01i() [3]byte { return lib.Inv() }
