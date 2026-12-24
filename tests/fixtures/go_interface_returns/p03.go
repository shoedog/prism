package main

type Store interface{ Get() string }

type A struct{}

func (A) Get() string {
	v := source()
	a := helper(v)
	b := helper(v)
	println(a, b)
	return v
}

type B struct{}

func (B) Get() string {
	return "b"
}

func source() string { return "s" }

func helper(s string) string {
	return s
}

func use(s Store) {
	y := s.Get()
	sink(y)
}

func sink(s string) { println(s) }

func main() {
	use(A{})
	use(B{})
}
