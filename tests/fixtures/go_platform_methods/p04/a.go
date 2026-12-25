package p04

type I interface {
	Do04()
	Name04() string
}

func Use(i I) {
	i.Do04()
	i.Name04()
}

type T struct{}
