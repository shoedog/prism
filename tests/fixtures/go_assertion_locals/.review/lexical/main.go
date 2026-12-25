package p

type T interface{ A() }
type OnlyA struct{}

func (OnlyA) A() {}

type Both struct{}

func (Both) A() {}
func (Both) M() {}

func Local() {
	type any interface{ M() }
	var w any = Both{}
	_ = func() {
		x, ok := w.(T)
		if ok {
			x.A()
		}
	}
}

// An assertion directly on w is illegal. The interface conversion makes it legal.
func Generic[any interface{ M() }](w any) {
	var operand interface{ M() } = w
	_ = func() {
		x, ok := operand.(T)
		if ok {
			x.A()
		}
	}
}
