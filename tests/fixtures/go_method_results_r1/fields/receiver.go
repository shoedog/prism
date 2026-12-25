package fields

import "example.test/fold/fields/end"

type Host struct{ end.Interface }

func (x Host) embedded() { x.Interface.One().Mark() }

type Wrapper struct{ Base end.Base }

func (x Host) wrap() Wrapper { return Wrapper{} }

func (x Host) methodResultField() {
	p := x.wrap()
	p.Base.One().Mark()
}
