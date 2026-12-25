package partial

import . "strings"

var _ = Clone

func fromGlobalWithDotImport() {
	v := global.build()
	v.mark()
}
