package mirroruse

import "example.test/dep"

func use(x dep.Maker) { x.Build().Mark() }
