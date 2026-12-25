package second

type I interface {
	ID() int
	Stop()
}

type G struct{ id int }

func (g *G) ID() int {
	return g.id
}

func (g *G) Stop() {}

type T struct{ id int }

func (t *T) ID() int {
	return t.id
}

func inner(i I) int {
	x := i.ID()
	return x
}

func outer(i I) int {
	y := inner(i)
	z := y + 1
	return z
}
