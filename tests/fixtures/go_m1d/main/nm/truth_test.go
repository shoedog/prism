package nm

import (
	"os"
	"testing"

	"example.com/m1d/lib"
)

func TestRows(t *testing.T) {
	rows := []struct{ row, got, want string }{
		{"MN01", MN01(), "lib.T.M"},
		{"MN02", MN02(), "nm.local.M"},
		{"MN03", MN03(func() *lib.T { return &lib.T{} }), "lib.T.M"},
		{"MN04", MN04(), "lib.T.M"},
	}
	for _, r := range rows {
		if r.got != r.want {
			t.Errorf("%s: got %q, want %q", r.row, r.got, r.want)
		}
	}
	_ = use()
}

// TestNaiveProbe: the reading that takes `new` and `get` for the methods mk.new and mk.get. Must fail.
func TestNaiveProbe(t *testing.T) {
	if os.Getenv("M1D_PROBE") == "" {
		t.Skip("set M1D_PROBE=1")
	}
	if got := MN01(); got != "lib.U.M" {
		t.Errorf("MN01: go calls %q, the spelling reading says lib.U.M", got)
	}
	if got := MN04(); got != "lib.U.M" {
		t.Errorf("MN04: go calls %q, the spelling reading says lib.U.M", got)
	}
}
