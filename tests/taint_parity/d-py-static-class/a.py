import os

class Runner:
    @staticmethod
    def run(cmd):
        os.system(cmd)  # @SINK

def entry():
    t = input()  # @SRC
    Runner.run(t)
