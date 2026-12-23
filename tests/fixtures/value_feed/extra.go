package p

func r_e01(o *O) {
	src := source()
	o.Field = wrap(
		src,
	)
	sink(o.Field)
}

func r_e02(r *R) {
	r.Body = source()
	t := wrap(
		r.Body,
	)
	sink(t)
}

func r_e03(p0 string) {
	src := source()
	t := wrap(
		src,
	).(string)
	sink(t)
}

func r_e04(p0 string) {
	src := source()
	var t string = outer(
		1,
		inner(1, src),
	) // a comment after the statement
	sink(t)
}

func r_e05(p0 string) {
	src := source()
	t := T(
		src,
	)
	sink(t)
}

func r_x01(p0 string) {
	src := source()
	t := wrap(
		[]string{src},
	)
	sink(t)
}

func r_x03(p0 string) {
	src := source()
	t := len(
		src,
	)
	sink(t)
}

func r_x06(p0 string) {
	src := source()
	t := wrap(
		&src,
	)
	sink(t)
}

func r_x07(p0 string) {
	src := source()
	t, err := load(
		src,
	)
	use(err)
	sink(t)
}

func r_x08(p0 string) {
	src := source()
	t := wrap(
		func(src string) string { return src }, 1,
	)
	sink(t)
}

func r_x09(p0 string) {
	src := source()
	t, _ := load(
		src,
	)
	sink(t)
}

func r_x10(p0 string) {
	src := source()
	t := wrap(
		src...,
	)
	sink(t)
}

func r_x12(p0 string) {
	src := source()
	a := wrap(
		src,
	); t := clean()
	use(a)
	sink(t)
}

func r_x13(p0 string) {
	src := source()
	t := wrap(
		src == "a",
	)
	sink(t)
}

func r_x14(p0 string) {
	src := source()
	t := unsafe.Sizeof(
		src,
	)
	sink(t)
}

func r_x15(p0 string) {
	src := source()
	var (
		a, t = wrap(
			src,
		), clean()
	)
	use(a)
	sink(t)
}

func r_x16(p0 string) {
	src := source()
	t := wrap(
		func() string { return src }(),
	)
	sink(t)
}
