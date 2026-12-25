//go:build shadow

package app

import "example.test/fold/pkg/v2"

func use() { pkg.F.One().Mark() }
