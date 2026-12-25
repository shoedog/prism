package p09

type I interface {
	Do09()
	Name09() string
}

func Use(i I) {
	i.Do09()
	i.Name09()
}

type T struct{}
type Seen struct{}

func (*Seen) Do09()          {}
func (*Seen) Name09() string { return "" }
