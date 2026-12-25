package p23

type I interface {
	Do23()
	Name23() string
}

func Use(i I) {
	i.Do23()
	i.Name23()
}

type T struct{}
type G struct{}

func (*G) Do23()          {}
func (*G) Name23() string { return "" }

type C struct{}

func (*C) Do23()          {}
func (*C) Name23() string { return "" }

func Flow(i I) {
	result := i.Name23()
	println(result)
}
