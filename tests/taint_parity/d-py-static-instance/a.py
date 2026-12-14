import os

class Runner:
    @staticmethod
    def run(cmd):
        os.system(cmd)  # @SINK

    def entry(self):
        t = input()  # @SRC
        self.run(t)
