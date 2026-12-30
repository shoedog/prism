package defined

import (
	"reflect"
	"sync"
)

type Interface interface {
	Do()
	Name() string
}

func Call(i Interface) { i.Do(); i.Name() }

type Tag string

func (Tag) Name() string { return "" }

type Callback func()
type Slice []int
type Map map[string]int
type Unread struct{ *sync.Mutex }
type Fieldless struct {
	Tag
	Callback
	Slice
	Map
	Unread
}

func (Fieldless) Do() {}

var _ Interface = Fieldless{}

type Base struct{}

func (Base) Name() string { return "" }

type Mid struct{ Base }
type Namer interface{ Name() string; DefinedMark() }
type DefinedInterface Namer
type Ambiguous struct {
	DefinedInterface
	Base
}

func (Ambiguous) Do() {}

type Hidden struct {
	DefinedInterface
	Mid
}

func (Hidden) Do() {}

var _ Interface = Hidden{}

type Fields struct{ Name string }
type DefinedStruct Fields
type FieldCollision struct {
	DefinedStruct
	Base
}

func (FieldCollision) Do() {}

type rune struct{ Name string }
type ShadowedBasic rune
type BasicCollision struct {
	ShadowedBasic
	Base
	Unread
}

func (BasicCollision) Do() {}

type External reflect.Type
type ExternalWins struct {
	External
	Mid
}

func (ExternalWins) Do() {}

var _ Interface = ExternalWins{}
