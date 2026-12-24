package app

import "example.com/m1d/p2/kit"

// RB31: this file's `kit` is p2/kit; the field was declared with p1/kit in rb_decl_a.go.
func (s *Svc3) RB31() string {
	other := &kit.Client{}
	return s.c.Name() + "|" + other.Name()
}
