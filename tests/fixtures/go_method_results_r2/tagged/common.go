package tagged

type Base struct{}

func (Base) Mark() {}

type Result struct{ Base }
type Maker struct{}

func (Maker) Build() Result { return Result{} }
func chain(m Maker)         { m.Build().Mark() }
func local(m Maker)         { x := m.Build(); x.Mark() }
func written(x Result)      { x.Mark() }

type Plain struct{}

func (Plain) Mark() {}

type Other struct{}

func (Other) Mark() {}

type Only struct{ Embedded }
type Split struct{}
type Conflict struct{}
type Variant struct{}

func (Maker) Variant() Variant { return Variant{} }
func only(x Only)              { x.Build().Mark() }
func onlyLocal(x Only)         { v := x.Build(); v.Mark() }
func split(x Split)            { x.Build().Mark() }
func splitLocal(x Split)       { v := x.Build(); v.Mark() }
func conflict(x Conflict)      { x.Build().Mark() }
func conflictLocal(x Conflict) { v := x.Build(); v.Mark() }
func variant(x Maker)          { x.Variant().Mark() }
func variantLocal(x Maker)     { v := x.Variant(); v.Mark() }

type Embedded struct{}

func (Embedded) Build() Plain { return Plain{} }

type Override struct{ Embedded }

func override(x Override)      { x.Build().Mark() }
func overrideLocal(x Override) { v := x.Build(); v.Mark() }
