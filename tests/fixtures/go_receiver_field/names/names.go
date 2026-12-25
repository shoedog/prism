package names

type repo interface {
	GetNames() string
	PutNames()
}

type one struct{}

func (one) GetNames() string { return "1" }
func (one) PutNames()        {}

type two struct{}

func (*two) GetNames() string { return "2" }
func (*two) PutNames()        {}

type half struct{}

func (half) GetNames() string { return "h" }

type getter struct{}

func (getter) GetNames() string { return "e" }

type emb struct{ getter }

func (emb) PutNames() {}

type aliasRepo = repo

type definedRepo repo

type aliasOne = one

type Svc struct {
	a aliasRepo
	d definedRepo
	c aliasOne
}

func (s *Svc) FieldAlias()         { s.a.GetNames() }
func (s *Svc) FieldDefined()       { s.d.GetNames() }
func (s *Svc) FieldAliasConcrete() { s.c.GetNames() }

type Base struct{ r repo }

type AliasSvc = Base

func (s *AliasSvc) OwnerAlias() { s.r.GetNames() }

type DefinedSvc Base

func (s *DefinedSvc) OwnerDefined() { s.r.GetNames() }
