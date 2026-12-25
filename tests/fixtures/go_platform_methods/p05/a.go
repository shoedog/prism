package p05

type I interface {
	Do05()
	Name05() string
}

func Use(i I) {
	i.Do05()
	i.Name05()
}

type T struct{}
