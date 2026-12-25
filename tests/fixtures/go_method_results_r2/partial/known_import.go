package partial

import (
	_ "embed"
	"example.test/terminal/foreign"
)

var _ foreign.Result
var global Maker

func fromGlobal() {
	v := global.build()
	v.mark()
}

func fromVar() {
	var m Maker
	v := m.build()
	v.mark()
}
