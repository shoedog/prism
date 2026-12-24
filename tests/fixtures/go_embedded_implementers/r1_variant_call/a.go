//go:build linux || windows

package variantcall

import variants "example.test/e/r1_variants"

func Call(w variants.Wrapper) { w.Name() }
