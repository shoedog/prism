package arraynames

type MethodPair interface {
	Select()
	TagSelect()
}

func UseMethodPair(i MethodPair) { i.Select() }

type Clean struct{}

func (Clean) Select() {} // target of UseMethodPair

type CleanWrapper struct{ Clean }

func (CleanWrapper) TagSelect() {}

// Deliberately invalid Go. Value and pointer receivers share one method namespace.
type ReceiverConflict struct{}

func (ReceiverConflict) Select()  {}
func (*ReceiverConflict) Select() {}

type ConflictingWrapper struct{ ReceiverConflict }

func (ConflictingWrapper) TagSelect() {}

func UseConflictingSelector(w ConflictingWrapper) { w.Select() }

// Deliberately invalid Go. A defined type cycle cannot prove a fieldless embed.
type RecursiveScalar RecursiveScalar

func (RecursiveScalar) Select() {}

type RecursiveWrapper struct{ RecursiveScalar }

func (RecursiveWrapper) TagSelect() {}

var _ MethodPair = CleanWrapper{}

type AliasedMethod interface {
	WithAlias(int)
	TagAlias()
}

func UseAliasedMethod(i AliasedMethod) { i.WithAlias(0) }

type KnownAlias = int

type KnownSignature struct{}

func (KnownSignature) WithAlias(KnownAlias) {} // target of UseAliasedMethod

type KnownWrapper struct{ KnownSignature }

func (KnownWrapper) TagAlias() {}

var _ AliasedMethod = KnownWrapper{}

// Deliberately invalid Go. An alias cycle does not supply a method signature.
type RecursiveAlias = RecursiveAlias

type UnknownSignature struct{}

func (UnknownSignature) WithAlias(RecursiveAlias) {}

type UnknownSignatureWrapper struct{ UnknownSignature }

func (UnknownSignatureWrapper) TagAlias() {}
