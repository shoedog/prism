package app

import "example.com/m1d/lib"

// SR rows: direct calls `s.Do()` where the qualifier is spelled like the method receiver, or like `self`/`this`/`cls`.

// SR01: plain self call.
func (s *Svc) SR01() string { return s.Do("a") }

// SR02: select receive.
func (s *Svc) SR02(ch <-chan *Other) string {
	select {
	case s := <-ch:
		return s.Do("a")
	}
}

// SR03: `:=` in a nested block.
func (s *Svc) SR03(o *Other) string {
	{
		s := o
		return s.Do("a")
	}
}

// SR04: type-switch default binding: `s` has the interface type of the operand.
func (s *Svc) SR04(d lib.Doer) string {
	switch s := d.(type) {
	default:
		return s.Do("a")
	}
}

// SR05: a function literal's parameter.
func (s *Svc) SR05() string {
	f := func(s *Other) string { return s.Do("a") }
	return f(&Other{})
}

// SR06: range variable.
func (s *Svc) SR06(os []*Other) string {
	for _, s := range os {
		return s.Do("a")
	}
	return ""
}

// SR07 to SR09: ordinary Go locals named self, this, cls.
func (s *Svc) SR07() string { self := &Other{}; return self.Do("a") }
func SR08() string          { this := &Other{}; return this.Do("a") }
func (s *Svc) SR09() string { cls := lib.A{}; return cls.Do("a") }

// SR10: captured receiver, direct call.
func (s *Svc) SR10() string {
	f := func() string { return s.Do("a") }
	return f()
}
