package no_test_file

// Only the test build has a type with both.
type W struct {
	half
	other
}

var _ I = W{}
