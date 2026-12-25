package p01

type I interface {
	Do01()
	Name01() string
}

func Use(i I) {
	i.Do01()
	i.Name01()
}

type T struct{}
