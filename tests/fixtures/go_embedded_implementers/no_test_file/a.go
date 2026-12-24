package no_test_file

type I interface {
	Do()
	Name() string
}

func Use(i I) {
	i.Do()
	i.Name()
}

type Seen struct{}

func (Seen) Do() {} // target

func (Seen) Name() string { return "" } // target

type half struct{}

func (half) Do() {}

type other struct{}

func (other) Name() string { return "" }
