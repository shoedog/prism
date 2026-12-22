// Package nm: a METHOD named `new` and a method named `get` (review finding 3). The builtin `new` stays visible.
package nm

import "example.com/m1d/lib"

type mk struct{}

func (mk) new() *lib.U { return &lib.U{} }
func (mk) get() *lib.U { return &lib.U{} }

type local struct{}

func (l *local) M(s string) string { return "nm.local.M" }

func MN01() string { x := new(lib.T); return x.M("a") }
func MN02() string { x := new(local); return x.M("a") }

// MN03, MN04: `get` is a function VALUE (parameter, local), not the method mk.get.
func MN03(get func() *lib.T) string { x := get(); return x.M("a") }

func MN04() string {
	get := func() *lib.T { return &lib.T{} }
	x := get()
	return x.M("a")
}

func use() string { return mk{}.new().M("a") + mk{}.get().M("a") }
