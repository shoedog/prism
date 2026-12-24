package arraynames

import (
	"context"

	// Deliberately invalid Go. This collides with the package's DotWidth.
	. "example.test/arraynames/width"
)

type DotConflict struct{}

// Qualify the element type so only the length needs a bare name binding.
func (DotConflict) Width() (out [DotWidth]context.Context) { return }

type DotConflictWrapper struct{ DotConflict }

func (DotConflictWrapper) WidthTag() {}
