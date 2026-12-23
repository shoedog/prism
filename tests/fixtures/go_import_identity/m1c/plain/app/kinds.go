package app

import "example.test/plain/kinds"

func ON05() []int { return kinds.Map([]int{1}) }

func ON03v() string { return kinds.Hook() }

func ON03t() kinds.Num { return kinds.Num(3) }

func ON04() string { return kinds.Run() }
