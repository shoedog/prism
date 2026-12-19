module example.test/rp1

go 1.16

require (
	example.test/dep v0.0.0
	example.test/dep2 v1.2.3
)

replace example.test/dep => ./third_party/dep

replace example.test/dep2 v1.2.3 => ./third_party/dep2

replace example.test/trans => ./third_party/trans
