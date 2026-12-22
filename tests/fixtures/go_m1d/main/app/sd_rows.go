package app

import (
	"bytes"
	"sync"
)

// dcSD: same-file decoys named like standard-library methods.
type dcSD struct{}

func (dcSD) Lock()          {}
func (dcSD) String() string { return "app.dcSD.String" }

type stdSvc struct {
	mu  sync.Mutex
	buf *bytes.Buffer
}

// SD01, SD02: a field of the method receiver whose type is a standard-library type.
func (s *stdSvc) SD01() string { s.mu.Lock(); defer s.mu.Unlock(); return "locked" }
func (s *stdSvc) SD02() string { return s.buf.String() }

// SD03: the same field behind a parameter (today's lane).
func SD03(s *stdSvc) string { return s.buf.String() }
