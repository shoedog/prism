package app

import (
	"example.com/m1d/conv"
	"example.com/m1d/platc"
)

// dcCV: a same-file METHOD named Num, and String.
type dcCV struct{}

func (dcCV) Num(n int) string { return "app.dcCV.Num" }
func (dcCV) String() string   { return "app.dcCV.String" }
func (dcCV) T(n int) int      { return -1 }

func one() int { return 1 }

func CV01(n int) string { d := conv.Num(n); return d.String() }
func CV02(n int) string { return conv.Num(n).String() }
func CV03(n int) int    { return conv.Fn(n) }
func CV04(n int) int    { return conv.Hook(n) }
func CV05() string      { return conv.Num(one()).String() }

// CV06: a local value shadows the import: conv.Num(n) is a METHOD call.
func CV06(n int) string {
	conv := dcCV{}
	return conv.Num(n)
}

// CV07: platc.T is a type on linux and a function elsewhere.
func CV07(n int) int { return int(platc.T(n)) }

// CV08: conversion to a type of the caller's own package and to predeclared types.
type myNum int

func (m myNum) String() string { return "app.myNum.String" }

func CV08(n int) string { return myNum(n).String() + string(rune(n)) }
