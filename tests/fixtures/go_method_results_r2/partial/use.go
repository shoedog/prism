package partial

import "fmt"

var _ = fmt.Sprint

type Maker struct{}
type Holder struct{ Member Maker }
type Result struct{}

func (Maker) build() Result { return Result{} }
func (Result) mark()        {}

func fromField(h Holder) {
	v := h.Member.build()
	v.mark()
}

func shadowed(m Maker) {
	type Result struct{}
	var _ Result
	v := m.build()
	v.mark()
}

func outsideShadow(m Maker) {
	{
		type Result struct{}
		var _ Result
	}
	v := m.build()
	v.mark()
}
