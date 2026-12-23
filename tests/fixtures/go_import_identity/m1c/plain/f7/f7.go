package f7

import (
	"example.test/plain/f7/dep/v2"
	"example.test/plain/f7/lib2"
)

type B struct{}

func (B) M() [2]byte { return [2]byte{} }

type Local struct{}

func (Local) Build() B { return B{} }

func R7a(lib Local) [2]byte {
	v := lib.Build()
	return v.M()
}

func R7b(lib2 Local) [2]byte {
	v := lib2.Build()
	return v.M()
}

func R7c(lib2 Local) [2]byte {
	var v B
	v = lib2.Build()
	return v.M()
}

func R7d() [1]byte {
	v := lib.Build()
	return v.M()
}

func R7e() [1]byte {
	v := lib2.Build()
	return v.M()
}
