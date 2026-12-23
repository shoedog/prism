package main

/*
static int F(void) { return 7; }
*/
import "C"

import "fmt"

func CG11() int { return int(C.F()) }

func main() { fmt.Println(CG11()) }
