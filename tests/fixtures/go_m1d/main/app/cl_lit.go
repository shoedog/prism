package app

// CL25: a value literal of a type of the caller's package as the receiver expression, no local.
type litV struct{}

func (litV) Tag() string { return "app.litV.Tag" }

// dcLit: same-file decoy.
type dcLit struct{}

func (dcLit) Tag() string { return "app.dcLit.Tag" }

func CL25() string { return litV{}.Tag() }
