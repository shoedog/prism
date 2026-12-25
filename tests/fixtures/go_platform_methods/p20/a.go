package p20

type I interface {
	Do20()
	Name20() string
}

func Use(i I) {
	i.Do20()
	i.Name20()
}

type T struct{}
