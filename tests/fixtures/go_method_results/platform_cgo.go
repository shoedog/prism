package results

import "C"

func (Platform) CgoEqual() Result    { return Result{} }
func (Platform) CgoDifferent() Other { return Other{} }
