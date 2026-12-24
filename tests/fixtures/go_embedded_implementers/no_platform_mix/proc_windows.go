package no_platform_mix

type proc struct{ handle uintptr }

func (*proc) Name() string { return "" }
