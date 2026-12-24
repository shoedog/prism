package buildcall

import build "example.test/e/r1_build"

var _ Interface = build.ByMethod{}
var _ Interface = build.ByInterface{}
var _ Interface = build.ByMid{}
var _ Interface = build.Stable{}

func CallLinux(i Interface) { i.Do(); i.Name() }
