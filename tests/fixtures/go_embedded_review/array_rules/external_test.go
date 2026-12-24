package arrayrules_test

const ExternalSize = 4

type Width interface {
	Width() [ExternalSize]byte
	WidthTag()
}

func UseExternalTest(i Width) { i.Width() }

type TestBase struct{}

func (TestBase) Width() (out [ExternalSize]byte) { return } // target of UseExternalTest

type TestWidth struct{ TestBase }

func (TestWidth) WidthTag() {}

var _ Width = TestWidth{}
