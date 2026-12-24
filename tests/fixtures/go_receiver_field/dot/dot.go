package dot

import . "example.test/f/store"

type Svc struct{ r Repo }

func (s *Svc) DotImport() { s.r.GetStore() }
