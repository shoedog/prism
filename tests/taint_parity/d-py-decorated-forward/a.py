import os

def passthrough(fn):
    def wrapper(self, x):
        return fn(self, x)
    return wrapper

class Runner:
    @passthrough
    def run(self, cmd):
        os.system(cmd)  # @SINK

    def entry(self):
        t = input()  # @SRC
        self.run(t)
