package main

import "fmt"

type API interface {
	Run() string
	Ready()
}
type Service struct{ api API }
type Good struct{}

func (Good) Run() string { return "good" }
func (Good) Ready()      {}

type Split struct{}

func (s Service) ThroughField() string { return s.api.Run() }
func ThroughParam(api API) string      { return api.Run() }
func main()                            { fmt.Println(Service{Good{}}.ThroughField(), ThroughParam(Good{})) }
