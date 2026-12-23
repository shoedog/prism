package seeds

type box struct{ value string }

func observe(s string) {}

func wrappedEarlier(obj *box, src string) {
	observe(obj.value) // sink
	obj.value = wrap(
		src, // seed
	)
	observe(obj.value) // later
}

func oneLineEarlier(obj *box, src string) {
	observe(obj.value) // sink
	obj.value = wrap(src) // seed
	observe(obj.value) // later
}

func wrappedReadAfter(obj *box, src string, flag bool) {
	if flag {
		obj.value = wrap(
			src, // seed
		)
		observe(obj.value) // later
	} else {
		observe(obj.value) // sink
	}
}

func oneLineReadAfter(obj *box, src string, flag bool) {
	if flag {
		obj.value = wrap(src) // seed
		observe(obj.value) // later
	} else {
		observe(obj.value) // sink
	}
}

func wrappedLoop(obj *box, src string, items []string) {
	for range items {
		observe(obj.value) // sink
		obj.value = wrap(
			src, // seed
		)
	}
	observe(obj.value) // later
}

func oneLineLoop(obj *box, src string, items []string) {
	for range items {
		observe(obj.value) // sink
		obj.value = wrap(src) // seed
	}
	observe(obj.value) // later
}

func wrappedReadBefore(obj *box, src string, flag bool) {
	if flag {
		observe(obj.value) // sink
	} else {
		obj.value = wrap(
			src, // seed
		)
		observe(obj.value) // later
	}
}

func oneLineReadBefore(obj *box, src string, flag bool) {
	if flag {
		observe(obj.value) // sink
	} else {
		obj.value = wrap(src) // seed
		observe(obj.value) // later
	}
}
