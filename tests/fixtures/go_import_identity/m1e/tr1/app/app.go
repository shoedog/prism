package app

import (
	"net/http"

	"example.test/tr1/alt"
	"example.test/tr1/one"
)

func TR01(r *http.Request) error { return alt.Run(r.URL.Query().Get("c")) }

func TR02(r *http.Request) error { return one.Run(r.URL.Query().Get("c")) }
