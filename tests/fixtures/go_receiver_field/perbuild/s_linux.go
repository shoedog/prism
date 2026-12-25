package perbuild

type OnlyLinux struct{ c common }

func (s *OnlyLinux) StructInOneBuild() { s.c.GetBuild() }
