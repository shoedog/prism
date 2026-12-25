package p22

type I interface {
	Do22()
	Name22() string
}

func Use(i I) {
	i.Do22()
	i.Name22()
}

type T struct{}
type G struct{}

func (*G) Do22()          {}
func (*G) Name22() string { return "" }
