package app

import "example.test/cgoprofiles/cgoonly/lib"

func Use() int { _, v := lib.F(); return v.Mark() }

func UseTyped(v lib.Record) int { return v.Mark() }
