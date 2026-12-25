package ifaceembed

import "example.test/f/store"

type wide interface {
	store.Repo
	MoreWide()
}

type narrow interface{ MoreWide() }

type both interface {
	narrow
	LastWide()
}

type full struct{ store.Mem }

func (*full) MoreWide() {}
func (*full) LastWide() {}

type Svc struct {
	w wide
	b both
}

func (s *Svc) EmbedsForeign()      { s.w.MoreWide() }
func (s *Svc) EmbedsForeignStore() { s.w.GetStore() }
func (s *Svc) EmbedsLocal()        { s.b.MoreWide() }
