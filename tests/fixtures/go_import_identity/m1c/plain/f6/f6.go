package f6

import self "example.test/plain/lib"

type Outer struct{}

func (Outer) F() [1]byte { return [1]byte{} }

type Inner struct{}

func (Inner) F() [2]byte { return [2]byte{} }

func (o Outer) R6a(self Inner) [2]byte { return self.F() }

func (o Outer) R6b() [2]byte {
	{
		o := Inner{}
		return o.F()
	}
}

func (o Outer) R6c() [1]byte { return o.F() }

func R6d() string { return self.F() }
