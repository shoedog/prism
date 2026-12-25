package embiface

type repo interface {
	GetEI() string
	PutEI()
}

type one struct{}

func (one) GetEI() string { return "1" }
func (one) PutEI()        {}

type two struct{}

func (*two) GetEI() string { return "2" }
func (*two) PutEI()        {}

type half struct{}

func (half) GetEI() string { return "h" }

type getter struct{}

func (getter) GetEI() string { return "e" }

type emb struct{ getter }

func (emb) PutEI() {}

type Client struct {
	repo
	name string
}

func OnInterface(r repo)     { r.GetEI() }
func OnInterfaceMore(r more) { r.GetEI() }
func OnParam(c *Client)      { c.GetEI() }
func (c *Client) OwnCall()   { c.GetEI() }

type Own struct{ repo }

func (Own) GetEI() string { return "own" }

func OwnHides(c Own)     { c.GetEI() }
func OwnOtherName(c Own) { c.PutEI() }

type Outer struct{ *Client }

func ByPointer(o Outer) { o.GetEI() }

type Outer2 struct{ Outer }

func Deep(o *Outer2) { o.GetEI() }

type Svc struct{ c *Client }

func (s *Svc) FieldOfStruct() { s.c.GetEI() }

type more interface {
	repo
	MoreEI()
}

func (one) MoreEI() {}

type Nested struct{ more }

func NestedInterface(n Nested) { n.GetEI() }

type aliasRepo = repo

type OfAlias struct{ aliasRepo }

func AliasEmbedded(a OfAlias) { a.GetEI() }

type Gen[T any] struct {
	repo
	t T
}

func Generic(g Gen[int]) { g.GetEI() }
