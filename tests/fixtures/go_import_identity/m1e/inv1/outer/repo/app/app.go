package app

import "example.test/lib"

func IV01() int { return len(lib.F()) }

func IV03() int { v := lib.New(); return len(v.M()) }

func IV04(t lib.T) int { return len(t.M()) }
