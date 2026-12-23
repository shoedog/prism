package p

func r_g01(p0 string) {
	src := source()
	t := wrap(src, 1)
	sink(t)
}

func r_g02(p0 string) {
	src := source()
	t := wrap(
		src,
		1,
	)
	sink(t)
}

func r_g03(p0 string) {
	src := source()
	t := wrap(src,
		1)
	sink(t)
}

func r_g04a(p0 string) {
	src := source()
	t := src +
		"x"
	sink(t)
}

func r_g04b(p0 string) {
	src := source()
	t := "x" +
		src
	sink(t)
}

func r_g05(p0 string, b *B) {
	src := source()
	t := b.
		With(src).
		Build()
	sink(t)
}

func r_g05x(p0 string, b *B) {
	src := source()
	t := b.With(src).Build()
	sink(t)
}

func r_g06(p0 string) {
	src := source()
	t := fmt.Sprintf(
		"%s",
		src,
	)
	sink(t)
}

func r_g07a(p0 string) {
	src := source()
	t, u := src, 1
	use(t)
	sink(u)
}

func r_g07b(p0 string) {
	src := source()
	t, u := pair(
		src,
	)
	use(t)
	sink(u)
}

func r_g08(p0 string) {
	src := source()
	if t, err := load(
		src,
	); err == nil {
		sink(t)
	}
}

func r_g09(p0 string) {
	src := source()
	if t, err := load(src); err == nil {
		sink(t)
	}
}

func hG10(a string) string {
	return wrap(
		a,
	)
}

func r_g10(p0 string) {
	src := source()
	t := hG10(src)
	sink(t)
}

func hG10x(a string) string {
	return wrap(a)
}

func r_g10x(p0 string) {
	src := source()
	t := hG10x(src)
	sink(t)
}

func hG11(a string, b int) {
	sink(a)
}

func r_g11(p0 string) {
	src := source()
	hG11(
		src,
		1,
	)
}

func hG11b(a string, b int) string {
	return a
}

func r_g11b(p0 string) {
	src := source()
	t := hG11b(
		src,
		1,
	)
	sink(t)
}

func r_g12a(p0 string) {
	src := source()
	t := func() string { return src }
	sink(t)
}

func r_g12b(p0 string) {
	src := source()
	t := run(func() {
		use(src)
	})
	sink(t)
}

func r_g13(p0 string) {
	src := source()
	a := wrap(src); t := clean()
	use(a)
	sink(t)
}

func r_g14(p0 string) {
	src := source()
	t := &T{
		Name: src,
	}
	sink(t)
}

func r_g15(p0 string) {
	src := source()
	var t = wrap(
		src,
	)
	sink(t)
}

func r_g16(p0 string) {
	src := source()
	t := ""
	t += wrap(
		src,
	)
	sink(t)
}

func r_g17(p0 string) {
	src := source()
	for _, t := range items(
		src,
	) {
		sink(t)
	}
}

func r_g17x(p0 string) {
	src := source()
	for _, t := range items(src) {
		sink(t)
	}
}

func r_g20(p0 string) {
	src := source()
	t := ""
	if src != "" { t = clean() }
	sink(t)
}

func r_g22(p0 string) {
	src := source()
	var a, t = wrap(src), clean()
	use(a)
	sink(t)
}

func r_g23(p0 string, o *O) {
	src := source()
	o.field =
		src
	sink(o.field)
}

func hG40(a string) string {
	return clean()
}

func r_g40(p0 string) {
	src := source()
	t := hG40(src)
	sink(t)
}

func hG41(a string) string {
	return clean()
}

func r_g41(p0 string) {
	src := source()
	t := hG41(
		src,
	)
	sink(t)
}

