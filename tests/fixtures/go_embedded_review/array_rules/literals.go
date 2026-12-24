package arrayrules

type Box[T any] struct{}

type LiteralShapes interface {
	Shapes(map[[0x4]byte]Box[[0o5]byte], [][2e1]byte) (['\'']byte, [']']byte)
	ShapesTag()
}

func UseLiteralShapes(i LiteralShapes) { i.Shapes(nil, nil) }

type Literals struct{}

func (Literals) Shapes(_ map[[0x4]byte]Box[[0o5]byte], _ [][2e1]byte) (quote ['\'']byte, bracket [']']byte) { // target of UseLiteralShapes
	return
}

type LiteralWrapper struct{ Literals }

func (LiteralWrapper) ShapesTag() {}

var _ LiteralShapes = LiteralWrapper{}

type DifferentLiteral struct{}

func (DifferentLiteral) Shapes(_ map[[0x4]byte]Box[[0o5]byte], _ [][2e1]byte) (quote ['"']byte, bracket [']']byte) {
	return
}

type DifferentLiteralWrapper struct{ DifferentLiteral }

func (DifferentLiteralWrapper) ShapesTag() {}
