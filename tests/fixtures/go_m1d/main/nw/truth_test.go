package nw

import "testing"

func TestRows(t *testing.T) {
	if got := NW01(); got != "lib.U.M" {
		t.Errorf("NW01: got %q, want lib.U.M", got)
	}
}
