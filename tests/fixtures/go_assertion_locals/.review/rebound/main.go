package main

type Small interface{ Mark() }
type Big interface {
	Mark()
	Extra()
}
type A struct{}

func (A) Mark()  {}
func (A) Extra() {}

type C struct{}

func (C) Mark() {}

type Other struct{ f Big }
type H struct{}

func (h *H) Run() {
	func(h *Other) { h.f.(Small).Mark() }(&Other{f: A{}})
	{
		var h *Other = &Other{f: A{}}
		h.f.(Small).Mark()
	}
	{
		h := &Other{f: A{}}
		h.f.(Small).Mark()
	}
	if h := newOther(); h != nil {
		h.f.(Small).Mark()
	}
	func() (h *Other) { h = newOther(); h.f.(Small).Mark(); return }()
}
func newOther() *Other { return &Other{f: A{}} }
func main()            { (&H{}).Run() }
