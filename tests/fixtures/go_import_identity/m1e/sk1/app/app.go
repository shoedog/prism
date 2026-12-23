package app

import "example.test/sk1/lib"

func SK01() int { return len(lib.F()) }

func SK02() [3]byte { return lib.Inv() }
