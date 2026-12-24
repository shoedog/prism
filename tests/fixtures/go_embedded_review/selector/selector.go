package selector

type Parent interface{ Clash() }
type Outer interface{ Parent }
type Concrete struct{}

func (Concrete) Clash() {}

type EqualOwner struct {
	Outer
	Concrete
}

func (EqualOwner) Do() {}

type Equal interface {
	Clash()
	Do()
}

func EqualDepth(i Equal) { i.Clash(); i.Do() }

type Shared struct{}

func (Shared) Ambiguous() {}

type Left struct{ Shared }
type Right struct{ Shared }
type StableBody struct{}

func (StableBody) Stable() {}

type DiamondOwner struct {
	Left
	Right
	StableBody
}

func (DiamondOwner) DiamondTag() {}

type Stable interface {
	Stable()
	DiamondTag()
}

var _ Stable = DiamondOwner{}

func Diamond(i Stable) { i.Stable(); i.DiamondTag() }

type Variable struct{}
type AlwaysBody struct{}

func (AlwaysBody) Always() {}

type VaryingOwner struct {
	Variable
	AlwaysBody
}

func (VaryingOwner) VaryTag() {}

type ControlOwner struct{ AlwaysBody }

func (ControlOwner) ControlTag() {}

type VaryingTarget interface {
	Always()
	VaryTag()
}
type ControlTarget interface {
	Always()
	ControlTag()
}

var _ VaryingTarget = VaryingOwner{}
var _ ControlTarget = ControlOwner{}

func Varying(i VaryingTarget)        { i.Always() }
func VaryingControl(i ControlTarget) { i.Always() }
