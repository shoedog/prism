package platform_one

type proc struct{ pid int }

func (*proc) Do() {} // target

func (*proc) Name() string { return "" } // target
