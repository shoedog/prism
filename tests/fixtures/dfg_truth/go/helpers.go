package matrix

import "bytes"

func use(...interface{}) {}
func cond() bool        { return false }
func get() int          { return 0 }
func geterr() error     { return nil }

type T struct {
	f, g int
	a    *T
}

func (t *T) M()  {}
func (t T) V()   {}
func mk() *T     { return &T{} }
func sink(*T)    {}
func gen() []int { return nil }

// For the method-value rows of m_if2.go: a method from another file and an imported type.
func (n *if2N) sibPtr() *if2N { return n }
func if2MkBuf(s string) bytes.Buffer { return *bytes.NewBufferString(s) }
func if2BufVal(b bytes.Buffer) string { return b.String() }
