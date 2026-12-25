package main

type Need interface{ N() }
type NeedAlias = Need
type Want interface{ M() string }
type Good struct{}

func (Good) N()        {}
func (Good) M() string { return "good" }

type Other struct{}

func (Other) M() string { return "other" }

var packageValues = []Need{Good{}}
var writtenPackageValues []Need = packageValues

func packageRange() string {
	for _, v := range writtenPackageValues {
		x, _ := v.(Want)
		return x.M()
	}
	return ""
}

type Collection []Need
type mapCollection map[int]Need
type Layers struct{ A Layer }
type Layer struct{ B Values }
type Values struct{ C []Need }

func tooDeep(h Layers) string {
	for _, v := range h.A.B.C {
		x, _ := v.(Want)
		return x.M()
	}
	return ""
}

func named(vs Collection) string {
	for _, v := range vs {
		x, _ := v.(Want)
		return x.M()
	}
	return ""
}

func namedMap(vs mapCollection) string {
	for _, v := range vs {
		x, _ := v.(Want)
		return x.M()
	}
	return ""
}

func literalElement(vs []interface{ N() }) string {
	for _, v := range vs {
		x, _ := v.(Want)
		return x.M()
	}
	return ""
}

func assertedCollection(v any) string {
	vs, _ := v.(Collection)
	for _, item := range vs {
		x, _ := item.(Want)
		return x.M()
	}
	return ""
}

func alias(v NeedAlias) string {
	x, _ := v.(Want)
	return x.M()
}

func switched(v any) string {
	switch v := v.(type) {
	case Need:
		x, _ := v.(Want)
		return x.M()
	}
	return ""
}

type Box struct{ Err error }
type ErrorValue struct{}

func (ErrorValue) Error() string { return "error" }

func universeField(v any) string {
	box, _ := v.(Box)
	return box.Err.Error()
}

func main() {
	println(packageRange(), tooDeep(Layers{Layer{Values{packageValues}}}), named(packageValues),
		namedMap(mapCollection{0: Good{}}), literalElement([]interface{ N() }{Good{}}),
		assertedCollection(Collection(packageValues)), alias(Good{}), switched(Good{}),
		universeField(Box{ErrorValue{}}))
}
