package app

import "example.com/m1d/p1/kit"

// Svc3.c is a p1/kit client: the field's type text `*kit.Client` must be read in THIS file.
type Svc3 struct{ c *kit.Client }

func newSvc3() *Svc3 { return &Svc3{c: &kit.Client{}} }
