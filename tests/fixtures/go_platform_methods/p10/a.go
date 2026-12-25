package p10

type I interface {
	Do10()
	Name10() string
}

func Use(i I) {
	i.Do10()
	i.Name10()
}

type T struct{}
