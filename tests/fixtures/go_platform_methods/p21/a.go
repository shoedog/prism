package p21

type I interface {
	Do21()
	Name21() string
}

func Use(i I) {
	i.Do21()
	i.Name21()
}

type T struct{}
type Seen struct{}

func (*Seen) Do21()          {}
func (*Seen) Name21() string { return "" }
