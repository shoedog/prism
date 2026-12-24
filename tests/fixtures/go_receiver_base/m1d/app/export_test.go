package app

// A method declared in a _test.go file of the package: visible to the package's tests only.
func (n *node) testOnly() string { return "app.node.testOnly" }

// TV01: a method of Svc declared in a test file calls it through the receiver's field.
func (s *Svc) tv01() string { return s.n.testOnly() }
