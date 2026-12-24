package arrayrules

type Identity[T any] = []T

type AliasRequirement interface {
	Stable() [][local]byte
	Variant() [][local]byte
}

type StableAliasRequirement interface {
	Stable() [][local]byte
	StableTag()
}

func UseStableAlias(i StableAliasRequirement) { i.Stable() }

type VariantAliasRequirement interface {
	Variant() [][local]byte
	VariantTag()
}

func UseVariantAlias(i VariantAliasRequirement) { i.Variant() }

type StableAlias struct{}

func (StableAlias) Stable() (out Identity[[local]byte]) { return } // target of UseStableAlias

type StableAliasWrapper struct{ StableAlias }

func (StableAliasWrapper) StableTag() {}

type VariantAlias struct{}

func (VariantAlias) Variant() (out Variant[[local]byte]) { return }

type VariantAliasWrapper struct{ VariantAlias }

func (VariantAliasWrapper) VariantTag() {}

var _ AliasRequirement = struct {
	StableAlias
	VariantAlias
}{}
