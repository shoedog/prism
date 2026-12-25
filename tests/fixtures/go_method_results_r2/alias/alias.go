package alias

import "example.test/terminal/foreign"

type Real struct{}

func (Real) Mark() {}

type Result struct{ Real }
type W = Result
type Alias = W
type Maker struct{}

func (Maker) Build() W          { return W{} }
func (Maker) Twice() Alias      { return Alias{} }
func (Maker) Abroad() foreign.W { return foreign.W{} }
func (Maker) Unique() Clear     { return Clear{} }

type Clear = Result

func chain(m Maker)       { m.Build().Mark() }
func local(m Maker)       { x := m.Build(); x.Mark() }
func twice(m Maker)       { m.Twice().Mark() }
func twiceLocal(m Maker)  { x := m.Twice(); x.Mark() }
func abroad(m Maker)      { m.Abroad().Mark() }
func abroadLocal(m Maker) { x := m.Abroad(); x.Mark() }
func unique(m Maker)      { m.Unique().Mark() }
func uniqueLocal(m Maker) { x := m.Unique(); x.Mark() }
func written(x W)         { x.Mark() }

type Factory struct{ Maker }

func intermediate(f Factory)      { f.Build().Mark() }
func intermediateLocal(f Factory) { x := f.Build(); x.Mark() }

type FW = Factory

func writtenIntermediate(f FW) { f.Build().Mark() }

func shadowed(m Maker) {
	type W struct{}
	var _ W
	m.Build().Mark()
	x := m.Build()
	x.Mark()
}
