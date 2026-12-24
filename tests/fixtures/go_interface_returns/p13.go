package main

type Store interface{ Get(k string) string }

type A struct{}

func (A) Get(k string) string {
	return k
}

type B struct{}

func (B) Get(k string) string {
	return k
}

func source() string { return "s" }

func f(p string) {
	g(p)
}

func g(q string) {
	h(q)
}

func h(r string) {
	println(r)
}

func use(s Store) {
	x := source()
	f(x)
	x2 := x
	x3 := x2
	x4 := x3
	x5 := x4
	g(x5)
	a := s.Get(x)
	c := A{}
	b := c.Get(
		x,
	)
	println(a, b)
}

func main() {
	use(A{})
	use(B{})
}
