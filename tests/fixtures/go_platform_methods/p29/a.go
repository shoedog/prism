package p29

type I interface {
	Do29()
	Name29() string
}

func Use(i I) {
	i.Do29()
	i.Name29()
}
type T struct{}
func (*T) Name29() string { return "" }
