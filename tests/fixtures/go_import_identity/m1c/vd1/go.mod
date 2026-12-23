module example.test/vd1

go 1.22

require (
	example.test/dep v1.0.0
	example.test/ext v1.0.0
)

replace example.test/dep => ./fork
