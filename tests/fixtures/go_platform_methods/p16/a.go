package p16

type I interface {
	Do16()
	Name16() string
}

func Use(i I) {
	i.Do16()
	i.Name16()
}
