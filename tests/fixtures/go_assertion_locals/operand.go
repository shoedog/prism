package assertions

import (
	"io"

	"example.org/assertions/foreign"
)

type OperandSource interface{ SourceOnly() }
type OperandEmbedded interface{ OperandSource }
type OperandTarget interface {
	TargetOnly() OperandResult
}
type OperandResult struct{}

func (OperandResult) End() {}

type OperandAllowed struct{}

func (*OperandAllowed) SourceOnly()               {}
func (*OperandAllowed) TargetOnly() OperandResult { return OperandResult{} }

type OperandDecoy struct{}

func (OperandDecoy) TargetOnly() OperandResult { return OperandResult{} }

type OperandBox struct{ F OperandSource }

type OperandReceiver struct {
	F     OperandSource
	Inner *OperandBox
	OperandEmbedded
	Items []OperandSource
}

func (b *OperandReceiver) assertions() {
	b.F.(OperandTarget).TargetOnly() // direct: own-field
	x, _ := b.F.(OperandTarget)
	x.TargetOnly()                         // local: own-field
	b.Inner.F.(OperandTarget).TargetOnly() // direct: own-pointer-field
	y, _ := b.Inner.F.(OperandTarget)
	y.TargetOnly()                                 // local: own-pointer-field
	b.OperandEmbedded.(OperandTarget).TargetOnly() // direct: own-embedded-field
	z, _ := b.OperandEmbedded.(OperandTarget)
	z.TargetOnly() // local: own-embedded-field
	f := func() {
		b.F.(OperandTarget).TargetOnly() // direct: captured-receiver
		x, _ := b.F.(OperandTarget)
		x.TargetOnly() // local: captured-receiver
	}
	_ = f
	{
		b := struct{ F any }{}
		b.F.(OperandTarget).TargetOnly() // direct: shadowed-receiver
		x, _ := b.F.(OperandTarget)
		x.TargetOnly() // local: shadowed-receiver
	}
	b.F.(OperandTarget).TargetOnly() // direct: own-rewritten
	w, _ := b.F.(OperandTarget)
	w = OperandDecoy{}
	w.TargetOnly() // local: own-rewritten
	for _, e := range b.Items {
		e.(OperandTarget).TargetOnly() // direct: range-field
		x, _ := e.(OperandTarget)
		x.TargetOnly() // local: range-field
	}
}

type OperandGeneric[T any] struct{ F OperandSource }

func (b OperandGeneric[T]) assertions() {
	b.F.(OperandTarget).TargetOnly() // direct: generic-receiver
	x, _ := b.F.(OperandTarget)
	x.TargetOnly() // local: generic-receiver
}

func operandRanges(items [2]OperandSource, keys map[OperandSource]OperandSource) {
	for _, e := range items {
		e.(OperandTarget).TargetOnly() // direct: range-array-param
		x, _ := e.(OperandTarget)
		x.TargetOnly() // local: range-array-param
	}
	for k, e := range keys {
		k.(OperandTarget).TargetOnly() // direct: range-key
		k0, _ := k.(OperandTarget)
		k0.TargetOnly()                // local: range-key
		e.(OperandTarget).TargetOnly() // direct: range-map-param
		x, _ := e.(OperandTarget)
		x.TargetOnly() // local: range-map-param
	}
	var local []OperandSource
	for _, e := range local {
		e.(OperandTarget).TargetOnly() // direct: range-local
		x, _ := e.(OperandTarget)
		x.TargetOnly() // local: range-local
	}
}

func operandSource() OperandSource { return new(OperandAllowed) }

func operandParameter(v OperandSource) {
	v.(OperandTarget).TargetOnly() // direct: parameter
	x, _ := v.(OperandTarget)
	x.TargetOnly() // local: parameter
}

func operandField(b *OperandBox) {
	b.F.(OperandTarget).TargetOnly() // direct: field
	x, _ := b.F.(OperandTarget)
	x.TargetOnly() // local: field
}

func operandLocal(v OperandSource) {
	var src OperandSource = v
	src.(OperandTarget).TargetOnly() // direct: local
	x, _ := src.(OperandTarget)
	x.TargetOnly() // local: local
}

func operandCall() {
	operandSource().(OperandTarget).TargetOnly() // direct: result
	x, _ := operandSource().(OperandTarget)
	x.TargetOnly() // local: result
}

func operandAny(v any) {
	v.(OperandTarget).TargetOnly() // direct: any
	x, _ := v.(OperandTarget)
	x.TargetOnly() // local: any
}

func operandEmbedded(v OperandEmbedded) {
	v.(OperandTarget).TargetOnly() // direct: embedded
	x, _ := v.(OperandTarget)
	x.TargetOnly() // local: embedded
}

func operandPointer(v OperandSource) {
	v.(*OperandAllowed).TargetOnly() // direct: pointer
	x, _ := v.(*OperandAllowed)
	x.TargetOnly() // local: pointer
}

func operandWriteBefore(v OperandSource) {
	v.(OperandTarget).TargetOnly() // direct: write-before
	x, _ := v.(OperandTarget)
	x = OperandDecoy{}
	x.TargetOnly() // local: write-before
}

func operandWriteAfter(v OperandSource) {
	v.(OperandTarget).TargetOnly() // direct: write-after
	x, _ := v.(OperandTarget)
	x.TargetOnly() // local: write-after
	x = OperandDecoy{}
	_ = x
}

func operandWriteClosure(v OperandSource) {
	v.(OperandTarget).TargetOnly() // direct: closure
	x, _ := v.(OperandTarget)
	f := func() { x = OperandDecoy{} }
	f()
	x.TargetOnly() // local: closure
}

func operandAddress(v OperandSource) {
	v.(OperandTarget).TargetOnly() // direct: address
	x, _ := v.(OperandTarget)
	p := &(x)
	*p = OperandDecoy{}
	x.TargetOnly() // local: address
}

func operandReadClosure(v OperandSource) {
	v.(OperandTarget).TargetOnly() // direct: read-closure
	x, _ := v.(OperandTarget)
	f := func() { x.TargetOnly() } // local: read-closure
	f()
}

func operandShadow(v OperandSource) {
	v.(OperandTarget).TargetOnly() // direct: shadow
	x, _ := v.(OperandTarget)
	{
		x := OperandDecoy{}
		_ = &x
	}
	x.TargetOnly() // local: shadow
}

func operandRedeclare(v OperandSource, y any) {
	v.(OperandTarget).TargetOnly() // direct: redeclare
	x, _ := v.(OperandTarget)
	x, ok := y.(OperandTarget)
	if ok {
		x.TargetOnly() // local: redeclare
	}
}

func operandChain(v OperandSource) {
	v.(OperandTarget).TargetOnly().End() // direct: chain
	x, _ := v.(OperandTarget)
	x.TargetOnly().End() // local: chain
}

type OperandCrossPackage interface{ foreign.OperandRemote }
type OperandUnreadEmbed interface{ io.Reader }

func (*OperandAllowed) ExternalOperandOnly() {}

func operandImported(v OperandCrossPackage, unread OperandUnreadEmbed) {
	v.(OperandTarget).TargetOnly() // direct: imported-embed
	x, _ := v.(OperandTarget)
	x.TargetOnly()                      // local: imported-embed
	unread.(OperandTarget).TargetOnly() // direct: unread-embed
	y, _ := unread.(OperandTarget)
	y.TargetOnly() // local: unread-embed
}

type OperandSingle interface{ SingleOnly() }

func (OperandDecoy) SingleOnly() {}

func operandNameOnly(v OperandUnreadEmbed) {
	v.(OperandSingle).SingleOnly() // direct: name-only
	x, _ := v.(OperandSingle)
	x.SingleOnly() // local: name-only
}

type OperandExternalFields struct{ F io.Closer }

func (OperandDecoy) Close() error { return nil }

func operandExternal(v any) {
	x, _ := v.(io.Closer)
	x.Close() // local: external-target
	b, _ := v.(OperandExternalFields)
	b.F.Close() // local: external-field
}

type OperandSlice []int
type OperandDefined OperandSlice
type OperandWithField struct{ *OperandAllowed }
type OperandDefinedStruct OperandWithField
type NamedTarget interface{ NamedOnly() }

func (OperandDefined) NamedOnly()       {}
func (OperandDefinedStruct) NamedOnly() {}

func operandDefined(v OperandSource) {
	v.(NamedTarget).NamedOnly() // direct: defined
	x, _ := v.(NamedTarget)
	x.NamedOnly() // local: defined
}

type OperandSignature struct{}
type SignatureTarget interface{ SignatureOnly() }

func (OperandSignature) SourceOnly() int { return 0 }
func (OperandSignature) SignatureOnly()  {}

func operandSignature(v OperandSource) {
	v.(SignatureTarget).SignatureOnly() // direct: signature-limit
	x, _ := v.(SignatureTarget)
	x.SignatureOnly() // local: signature-limit
}
