package foreign

import (
	oddname "example.test/f/odd-dir"
	"example.test/f/sealed"
	"example.test/f/store"
	st "example.test/f/store"
)

type Repo interface{ GetLocal() string }

type local struct{}

func (local) GetLocal() string { return "" }
func (local) GetStore() string { return "" }

type mine struct{}

func (mine) GetStore() string { return "" }
func (mine) PutStore()        {}

type out struct{}

func (out) GetSealed() string { return "" }
func (out) seal()             {}

type Svc struct {
	p store.Repo
	n st.Repo
	o oddname.Repo
	s sealed.Repo
	l Repo
}

func (s *Svc) Plain()        { s.p.GetStore() }
func (s *Svc) ImportName()   { s.n.GetStore() }
func (s *Svc) OtherDirName() { s.o.GetOdd() }
func (s *Svc) Sealed()       { s.s.GetSealed() }
func (s *Svc) SameTypeName() { s.l.GetLocal() }

type Embeds struct{ store.Repo }

func (s *Embeds) SpelledForeignEmbed() { s.Repo.GetStore() }

// The receiver is called like an import.
func (store *Svc) ReceiverLikeImport() { store.p.GetStore() }
