package p08

type I interface {
	Do08()
	Name08() string
}

func Use(i I) {
	i.Do08()
	i.Name08()
}

type T struct{}
