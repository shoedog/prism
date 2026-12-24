package unread

import (
	"reflect"
	"sync"
)

type I interface {
	Do()
	Name() string
}

func Use(i I) {
	i.Do()
	i.Name()
}

type shallowName struct{}

func (shallowName) Name() string { return "" } // target

type unreadBranch struct{ *sync.Mutex }
type Shallow struct {
	shallowAlias
	unreadBranch
}

func (Shallow) Do() {} // target

var _ I = Shallow{}

type shallowAlias = shallowName

// The unread interface contributes Name at the same depth as sameName.
type sameName struct{}

func (sameName) Name() string { return "" }

type Equal struct {
	sameName
	reflect.Type
}

func (Equal) Do() {}

// Its Name wins over deepName.Name by depth, but no body for it is known.
type deepName struct{}

func (deepName) Name() string { return "" }

type middle struct{ deepName }
type Deeper struct {
	middle
	reflect.Type
}

func (Deeper) Do() {}

var _ I = Deeper{}

// Unread field contents do not hide the field's selector at its declaring depth.
type fieldName struct{}

func (fieldName) Name() string { return "" }

type Name = reflect.Type
type fieldBranch struct{ Name }
type Field struct {
	fieldName
	fieldBranch
}

func (Field) Do() {}

// A depth-zero method is certain even with a direct unread embed.
type Own struct{ *sync.Mutex }

func (Own) Do()          {}            // target
func (Own) Name() string { return "" } // target

var _ I = Own{}

// A defined struct retains the fields of its underlying struct. The Name
// field competes with opaquePromotion.Name at depth one.
type opaqueBase struct{ Name string }
type opaqueDefined opaqueBase
type opaquePromotion struct{}

func (opaquePromotion) Name() string { return "" }

type DefinedCollision struct {
	opaqueDefined
	opaquePromotion
	unreadBranch
}

func (DefinedCollision) Do() {}
