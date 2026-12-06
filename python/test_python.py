import pytest
from dependency_cache import DependencyCacheBase, Scenario, dependency_cached, plot_dependency_graph, temporary_override


class IncorrectInheritance:
    @dependency_cached()
    def A(self):
        return 1


class SimpleTestObj(DependencyCacheBase):
    def __init__(self, x, y):
        self.x = x
        self.y = y

    @dependency_cached()
    def A(self):
        return self.x

    @dependency_cached()
    def B(self):
        return self.y

    @dependency_cached(dependencies=["A", "B"])
    def C(self):
        return self.A() + self.B()


class HardTestObj(DependencyCacheBase):
    def __init__(self, x, y):
        self.x = x
        self.y = y

    @dependency_cached()
    def A(self):
        return self.x

    @dependency_cached()
    def B(self):
        return self.y

    @dependency_cached(dependencies=["A", "B"])
    def C(self):
        return self.A() + self.B()

    @dependency_cached(dependencies=["C"])
    def D(self):
        return self.C() * 2

    @dependency_cached(dependencies=["C"])
    def E(self):
        return self.C() * 3


class HarderTestObj(DependencyCacheBase):
    def __init__(self, x, y):
        self.x = x
        self.y = y

    @dependency_cached()
    def A(self):
        return self.x

    @dependency_cached()
    def B(self):
        return self.y

    @dependency_cached(dependencies=["A", "B"])
    def C(self):
        return self.A() + self.B()

    @dependency_cached(dependencies=["C"])
    def D(self):
        return self.C() * 2

    @dependency_cached(dependencies=["C"])
    def E(self):
        return self.C() * 3

    @dependency_cached(dependencies=["D", "E"])
    def F(self):
        return self.E() + self.D()


class UseCacheObj(DependencyCacheBase):
    def __init__(self, x):
        self.x = x

    @dependency_cached(use_cache=False)
    def A(self):
        return self.x

    @dependency_cached(dependencies=["A"])
    def B(self):
        return self.A() + 1


class FunctionCallObj(DependencyCacheBase):
    def __init__(self, x):
        self.x = x

    @dependency_cached()
    def A(self, x):
        return x + self.x

    @dependency_cached(dependencies=[("A", {"x": 0}), ("A", {"x": 1})])
    def B(self):
        total = 0
        for i in range(2):
            total += self.A(i)
        return total


class SerialisableObj(DependencyCacheBase):
    @dependency_cached(serialisable=True)
    def A(self):
        return None

    @dependency_cached(serialisable=True)
    def B(self):
        return None

    @dependency_cached(dependencies=["A", "B"])
    def C(self):
        a = self.A()
        b = self.B()
        if a and b:
            return a + b
        return None


class NonesObj(DependencyCacheBase):
    @dependency_cached()
    def A(self):
        return None


class AutoGraphBuildingObject(DependencyCacheBase):
    def __init__(self, x, y, build_graph):
        if build_graph:
            super().__init__()
        self.x = x
        self.y = y

    @dependency_cached()
    def A(self):
        return self.x

    @dependency_cached()
    def B(self):
        return self.y

    @dependency_cached(dependencies=["A", "B"])
    def C(self):
        return self.A() + self.B()

    @dependency_cached(dependencies=["A"])
    def D(self, a):
        return self.A() + a


def test_raises_typeerror():
    with pytest.raises(TypeError):
        c = IncorrectInheritance()
        c.A()


def test_incorrect_method_raises_valueerror():
    with pytest.raises(TypeError):

        class IncorrectMethod(DependencyCacheBase):
            @dependency_cached()
            def A():
                return 1

        c = IncorrectMethod()
        c.A()


@pytest.mark.parametrize(
    ("x_value", "y_value"),
    [
        (1, 2),
        (2_000, 3_000),
        ("1111", "2222"),
        (0, 0),
        (-1, 1),
        (3.14, -0.14),
    ],
)
def test_init(x_value, y_value):
    a = SimpleTestObj(x_value, y_value)

    assert isinstance(a, DependencyCacheBase)
    assert a is not None
    assert a.x == x_value
    assert a.y == y_value
    assert a.dependency_graph == {}
    assert a.validation_state == {}


@pytest.mark.parametrize(
    ("x_value", "y_value", "result"),
    [
        (1, 2, 3),
        (2_000, 3_000, 5_000),
        ("1111", "2222", "11112222"),
        (0, 0, 0),
        (-1, 1, 0.0),
        (3.14, -0.14, 3.0),
    ],
)
def test_calculation_simple(x_value, y_value, result):
    a = SimpleTestObj(x_value, y_value)

    assert a.C() == result

    assert a.dependency_graph == {"A": {"C"}, "B": {"C"}, "C": set()}
    assert a.validation_state == {"A": "valid", "B": "valid", "C": "valid"}

    a.update_cached_value("B", None)
    assert a.dependency_graph == {"A": {"C"}, "B": {"C"}, "C": set()}
    assert a.validation_state == {"A": "valid", "B": "valid", "C": "invalid"}


@pytest.mark.parametrize(
    ("x_value", "y_value", "result1", "result2"),
    [
        (1, 2, 6, 9),
        (2_000, 3_000, 10_000, 15_000),
        ("1111", "2222", "1111222211112222", "111122221111222211112222"),
        (0, 0, 0, 0),
        (-1, 1, 0.0, 0.0),
        (3.14, -0.14, 6.0, 9.0),
    ],
)
def test_calculation_hard(x_value, y_value, result1, result2):
    a = HardTestObj(x_value, y_value)

    assert a.D() == result1
    assert a.E() == result2

    assert a.dependency_graph == {"A": {"C"}, "B": {"C"}, "C": {"D", "E"}, "D": set(), "E": set()}
    assert a.validation_state == {"A": "valid", "B": "valid", "C": "valid", "D": "valid", "E": "valid"}

    a.update_cached_value("B", None)
    assert a.dependency_graph == {"A": {"C"}, "B": {"C"}, "C": {"D", "E"}, "D": set(), "E": set()}
    assert a.validation_state == {"A": "valid", "B": "valid", "C": "invalid", "D": "invalid", "E": "invalid"}


@pytest.mark.parametrize(
    ("x_value", "y_value", "result"),
    [
        (1, 2, 15),
        (2_000, 3_000, 25_000),
        ("1111", "2222", "1111222211112222111122221111222211112222"),
        (0, 0, 0),
        (-1, 1, 0.0),
        (3.14, -0.14, 15.0),
    ],
)
def test_calculation_harder(x_value, y_value, result):
    a = HarderTestObj(x_value, y_value)

    assert a.F() == result

    assert a.dependency_graph == {
        "A": {"C"},
        "B": {"C"},
        "C": {"D", "E"},
        "D": {"F"},
        "E": {"F"},
        "F": set(),
    }
    assert a.validation_state == {
        "A": "valid",
        "B": "valid",
        "C": "valid",
        "D": "valid",
        "E": "valid",
        "F": "valid",
    }

    a.update_cached_value("B", None)
    assert a.dependency_graph == {
        "A": {"C"},
        "B": {"C"},
        "C": {"D", "E"},
        "D": {"F"},
        "E": {"F"},
        "F": set(),
    }
    assert a.validation_state == {
        "A": "valid",
        "B": "valid",
        "C": "invalid",
        "D": "invalid",
        "E": "invalid",
        "F": "invalid",
    }


def test_permanently_invalid():
    c = UseCacheObj(2)
    assert c.dependency_graph == {}
    assert c.validation_state == {}
    c.B()
    assert c.dependency_graph == {"A": {"B"}, "B": set()}
    assert c.validation_state == {"A": "permanently invalid", "B": "permanently invalid"}


def test_plot_dependency_graph_raises():
    c = IncorrectInheritance()

    with pytest.raises(TypeError):
        plot_dependency_graph(c)  # ty: ignore testing raises error


def test_function_calls():
    c = FunctionCallObj(3)

    assert c.dependency_graph == {}
    assert c.validation_state == {}

    result = c.B()
    assert result == 7

    assert c.dependency_graph == {"B": set(), ("A", (("x", 0),)): {"B"}, ("A", (("x", 1),)): {"B"}}
    assert c.validation_state == {"B": "valid", ("A", (("x", 0),)): "valid", ("A", (("x", 1),)): "valid"}


def test_incorrect_decorator_format():
    with pytest.raises(ValueError):

        class IncorrectDependencyType(DependencyCacheBase):
            @dependency_cached(dependencies=[3, ("B", [1])])
            def A(self):
                return 1

            @dependency_cached()
            def B(self):
                return 2


@pytest.mark.parametrize(
    ("data", "result"),
    [
        ({"A": 1, "B": 2}, 3),
        ({"A": 1.45, "B": 2.55}, 4.0),
        ({"A": "1", "B": "2"}, "12"),
        ({"A": [1], "B": [2]}, [1, 2]),
    ],
)
def test_serialising_data(data, result):
    obj = SerialisableObj()

    obj.load_cache(data)

    assert obj.C() is not None

    assert obj.C() == result


def test_strict_get_raises():
    obj = NonesObj()

    with pytest.raises(KeyError):
        obj.get_cached_value("A")

    assert obj.A() is None

    assert obj.is_cached("A") is True

    assert obj.get_cached_value("A") is None

    obj.clear_cached_value("A")

    assert obj.is_cached("A") is False

    with pytest.raises(KeyError):
        obj.get_cached_value("A")

    assert obj.get_cached_value("A", strict=False) is None


@pytest.mark.parametrize(
    ("x", "y"),
    [
        (1, 2),
        (100.1, 200.2),
        (-55, -101),
    ],
)
def test_temporary_override(x, y):
    obj = SimpleTestObj(x, y)

    assert obj.C() == x + y

    with temporary_override([obj]):
        obj.update_cached_value("A", x * 10)

        assert obj.C() == x * 10 + y

        with temporary_override([obj]):
            obj.update_cached_value("B", y + 3000)

            assert obj.C() == x * 10 + (y + 3000)

        assert obj.C() == x * 10 + y

    assert obj.C() == x + y


def test_scenarios():
    objects = [SimpleTestObj(i, i**2) for i in range(1, 4)]
    for obj in objects:
        obj.C()

    scenario = Scenario(objects)

    assert scenario.map(lambda x: x.C()).collect(False) == [2, 6, 12]

    def tweak_object(x):
        x.update_cached_value("A", 1, must_contain=False)
        return x

    assert scenario.map(tweak_object).map(lambda x: x.C()).collect() == [2, 5, 10]

    assert scenario.map(tweak_object).map(lambda x: x.C()).filter(lambda x: x < 5).collect() == [2]

    assert [o.A() for o in objects] == [1, 2, 3]


def test_prebuilding_graph():
    c = AutoGraphBuildingObject(1, 2, False)
    assert c.dependency_graph == {}
    c = AutoGraphBuildingObject(1, 2, True)
    assert c.dependency_graph == {"C": set(), "B": set("C"), "A": set("C")}
