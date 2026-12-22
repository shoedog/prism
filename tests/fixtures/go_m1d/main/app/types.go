// Package app: caller rows for the receiver base (RB, SR, PR, BV), constructor locals (CL) and conversions (CV).
package app

import (
	"example.com/m1d/lib"
	"example.com/m1d/q"
)

type inner struct{ t *lib.T }

type Svc struct {
	t    *lib.T
	tv   lib.T
	n    *node
	d    lib.Doer
	in   inner
	hook func(string) string
}

func (s *Svc) Do(x string) string { return "app.Svc.Do" }

type node struct{}

func (n *node) add(s string) string { return "app.node.add" }

// Other has the field names of Svc with other types.
type Other struct {
	t *lib.U
	n *node2
}

func (o *Other) Do(x string) string { return "app.Other.Do" }

type node2 struct{}

func (n *node2) add(s string) string { return "app.node2.add" }

// Promotion fixtures (review finding 2): PS embeds *PT; PT embeds PD and q.Q; PD embeds PU.
// Both PU and q.Q have M. Go's selector rule picks the shallowest: PT.M is q.Q.M (depth 1), not PU.M (depth 2).
type PU struct{}

func (PU) M(s string) string { return "app.PU.M" }

type PD struct{ PU }
type PT struct {
	PD
	q.Q
}
type PS struct{ *PT }

// PE embeds only a local type: PE.M is PU.M, promoted, unique.
type PE struct{ PU }

type holder struct {
	pt *PT
	e  *PE
}

// FM: a FIELD named M at depth 0 hides the promoted method PU.M.
type FM struct {
	PU
	M func(string) string
}
type fmHolder struct{ fm *FM }

// IE embeds an interface.
type IE struct{ lib.Doer }
type ieHolder struct{ ie *IE }

// Svc4 reaches `t` only through an embedded struct (a promoted FIELD).
type base struct{ t *lib.T }
type Svc4 struct{ base }

// Alias and defined-type receivers.
type SvcAlias = Svc
type Sub Svc

// Generic receiver.
type Box[E interface{ M(string) string }] struct {
	v E
	t *lib.T
}

// Chain shapes.
type l2 struct{ t3 *lib.T }
type l1 struct{ l2 l2 }
type Deep struct {
	l1    l1
	items []*lib.T
	byKey map[string]*lib.T
}

func (d *Deep) get() *lib.T { return d.items[0] }

// Build variants: `conn` is declared once per platform (conn_linux.go, conn_other.go).
type netSvc struct{ c conn }

// Shallower suppliers that the legacy promotion walk skips: an embedded interface, a non-struct
// defined type, an alias of a type of another package. In each, M at depth 1 hides PU.M at depth 2.
type Mer interface{ M(s string) string }
type PT2 struct {
	PD
	Mer
}
type numM int

func (numM) M(s string) string { return "app.numM.M" }

type PT3 struct {
	PD
	numM
}
type QA = q.Q
type PT4 struct {
	PD
	QA
}

// PT5: the qualified embed sits at the SAME depth as the local supplier's parent and has no M:
// PU.M (depth 2) is the only M. A positive control for the refusal rule (deeper than an opaque embed: withheld).
type PT5 struct {
	PD
	lib.A
}

// E: a package-level type spelled like the type parameter of Box (decoy for a reader that
// resolves the field type text `E` at package scope).
type E struct{}

func (E) M(s string) string { return "app.E.M" }
