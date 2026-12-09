from _typeshed import SupportsGetItem
from typing import Any, final
from typing_extensions import disjoint_base

@disjoint_base
class DependencyCacheBase:
    def __init__(self, /, *_args, **_kwargs) -> None: ...
    def __new__(cls, /, *_args, **_kwargs) -> DependencyCacheBase: ...
    @property
    def cached_values(self, /) -> dict: ...
    def clear_cache(self, /) -> None: ...
    def clear_cached_value(self, /, method_name: str, **kwargs) -> None: ...
    @property
    def dependency_graph(self, /) -> dict: ...
    def dump_cache(self, /, order: SupportsGetItem[int, str] | None = None) -> dict: ...
    def get_cached_value(
        self, /, method_name: str, strict: bool = True, **kwargs
    ) -> Any | None: ...
    def is_cached(self, /, method_name: str, **kwargs) -> bool: ...
    def load_cache(
        self, /, data: dict, order: SupportsGetItem[int, str] | None = None
    ) -> None: ...
    def update_cached_value(
        self, /, method_name: str, value: Any, must_contain: bool = True, **kwargs
    ) -> None: ...
    @property
    def validation_state(self, /) -> dict: ...

@final
class Scenario:
    def __new__(cls, /, objects: SupportsGetItem[int, Any]) -> Scenario: ...
    def collect(self, /, parallel: bool = True) -> list[Any]: ...
    def filter(self, /, predicate: Any) -> Scenario: ...
    def map(self, /, func: Any) -> Scenario: ...

@final
class automagically_dependency_cached:
    """
    Decorator to cache a method while generating dependencies with AST analysis

    Attributes:
        use_cache: flag for if this method should ever cache, defaults to True
        dependencies: a list of method names that are called by this one,
            to include arguments, add a tuple of method_name and the dict of arguments by name, defaults to None
        track_runtime_dependencies: flag for dynamically adding methods when they are called, defaults to False
        serialisable: flag for if we can load / dump values from this method, defaults to False
    """
    def __call__(self, /, func: Any) -> Any: ...
    def __new__(
        cls,
        /,
        use_cache: bool = True,
        dependencies: Any | None = None,
        track_runtime_dependencies: bool = False,
        serialisable: bool = False,
    ) -> automagically_dependency_cached: ...

@final
class dependency_cached:
    """
    Decorator to cache a method while manually declaring the dependencies

    Attributes:
        use_cache: flag for if this method should ever cache, defaults to True
        dependencies: a list of method names that are called by this one,
            to include arguments, add a tuple of method_name and the dict of arguments by name, defaults to None
        track_runtime_dependencies: flag for dynamically adding methods when they are called, defaults to False
        serialisable: flag for if we can load / dump values from this method, defaults to False
    """
    def __call__(self, /, func: Any) -> Any: ...
    def __new__(
        cls,
        /,
        use_cache: bool = True,
        dependencies: Any | None = None,
        track_runtime_dependencies: bool = False,
        serialisable: bool = False,
    ) -> dependency_cached: ...

def temporary_override(objects: SupportsGetItem[int, Any]) -> Any: ...
