package impl

type plat struct{}

func (plat) Close() error { return nil }

func (plat) Name() string { return "" } // target
