package perbuild

type Svc struct {
	a perOS
	c common
	h host
}

type common interface {
	GetBuild() string
	PutBuild()
}

type any1 struct{}

func (any1) GetBuild() string { return "" }
func (any1) PutBuild()        {}

func (s *Svc) InterfacePerBuild()   { s.a.GetOS() }
func (s *Svc) ImplementerPerBuild() { s.c.GetBuild() }
func (s *Svc) FieldTypePerBuild()   { s.h.GetHost() }
