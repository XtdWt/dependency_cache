import argparse

from dependency_cache import DependencyCacheBase, Scenario, dependency_cached


class ExampleCalculation(DependencyCacheBase):
    """
    A
    |
    v
    B
    """

    def __init__(self, a):
        super().__init__()
        self.a = a

    @dependency_cached()
    def A(self):
        return self.a

    @dependency_cached(dependencies=["A"])
    def B(self):
        total = 0
        for _ in range(self.A()):
            for _ in range(self.A()):
                for _ in range(self.A()):
                    total += 1
        return total


if __name__ == "__main__":
    p = argparse.ArgumentParser()
    p.add_argument("--test", action="store_true")
    args = p.parse_args()

    print("example of passing objects into threads with `parallel=True` for Scenario")
    print("note: due to dependency on python interpreter, parallelism only available for python versions without GIL")
    print("also note: parallelism with ThreadPoolExecutor should also work")
    print("A")
    print("|")
    print("v")
    print("B")
    # arbitrary work, increase if your cpu is better than mine
    MAX_NUMBER = 200 if not args.test else 5

    # use scenario to parallelise our calculation, by passing the created objects into threads
    scenario = Scenario([ExampleCalculation(MAX_NUMBER) for _ in range(MAX_NUMBER)] + [ExampleCalculation(1)])
    total = sum(scenario.filter(lambda x: x.A() > 1).map(lambda x: x.B()).collect(parallel=True))
    print(f"{total=}")  # result = `MAX_NUMBER`^4 calculated by incrementing by 1
