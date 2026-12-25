package p07

type I interface {
	Do07()
	Name07() string
}

func Use(i I) {
	i.Do07()
	i.Name07()
}
