use pyo3::prelude::*;
use pyo3::types::{PyDict, PyTuple};

use crate::decorator::DependencyCacheDecorator;
use crate::py_introspection_utils::{
    normalise_function_signature_and_hash,
    parse_dependencies,
    validate_self_only_method,
    ast_inspect_method_dependencies,
};


/// Decorator to cache a method while manually declaring the dependencies
///
/// Attributes:
///     use_cache: flag for if this method should ever cache, defaults to True
///     dependencies: a list of method names that are called by this one,
///         to include arguments, add a tuple of method_name and the dict of arguments by name, defaults to None
///     track_runtime_dependencies: flag for dynamically adding methods when they are called, defaults to False
///     serialisable: flag for if we can load / dump values from this method, defaults to False
///
#[pyclass(name = "dependency_cached", frozen)]
pub struct ManualDependencyCacheDecoratorFactory {
    use_cache: bool,
    dependencies: Vec<(String, Py<PyDict>)>,
    track_runtime_dependencies: bool,
    serialisable: bool,
}

#[pymethods]
impl ManualDependencyCacheDecoratorFactory {

    #[new]
    #[pyo3(signature = (use_cache=true, dependencies=None, track_runtime_dependencies=false, serialisable=false))]
    fn new(
        py: Python<'_>,
        use_cache: bool,
        dependencies: Option<&Bound<'_, PyAny>>,
        track_runtime_dependencies: bool,
        serialisable: bool,
    ) -> PyResult<Self> {
        let parsed_deps = if let Some(list) = dependencies {
            parse_dependencies(py, list)?
        } else {
            Vec::new()
        };
        return Ok(Self {
            use_cache,
            dependencies: parsed_deps,
            track_runtime_dependencies,
            serialisable,
        });
    }

    fn __call__(&self, py: Python<'_>, func: Py<PyAny>) -> PyResult<DependencyCacheDecorator> {
        let method_name: String = func.getattr(py, "__name__")?.extract(py)?;
        let empty_args = PyTuple::empty(py);
        let hashed_dependencies: Vec<(isize, Py<PyTuple>)> = self
            .dependencies
            .iter()
            .map(|(method_name, kwargs)| {
                let (hash, args) = normalise_function_signature_and_hash(
                    py,
                    method_name,
                    None,
                    &empty_args,
                    Some(kwargs.bind(py)),
                )?;
                Ok((hash, args.unbind()))
            })
            .collect::<PyResult<Vec<_>>>()?;
        if self.serialisable {
            validate_self_only_method(py, func.bind(py))?;
        }
        return Ok(DependencyCacheDecorator {
            func,
            use_cache: self.use_cache,
            dependencies: hashed_dependencies,
            method_name,
            track_runtime_dependencies: self.track_runtime_dependencies,
            serialisable: self.serialisable,
        });
    }
}

/// Decorator to cache a method while generating dependencies with AST analysis
///
/// Attributes:
///     use_cache: flag for if this method should ever cache, defaults to True
///     dependencies: a list of method names that are called by this one,
///         to include arguments, add a tuple of method_name and the dict of arguments by name, defaults to None
///     track_runtime_dependencies: flag for dynamically adding methods when they are called, defaults to False
///     serialisable: flag for if we can load / dump values from this method, defaults to False
///
#[pyclass(name = "automagically_dependency_cached", frozen)]
pub struct AutomagicDependencyCacheDecoratorFactory {
    use_cache: bool,
    dependencies: Option<Vec<(String, Py<PyDict>)>>,
    track_runtime_dependencies: bool,
    serialisable: bool,
}

#[pymethods]
impl AutomagicDependencyCacheDecoratorFactory {
    #[new]
    #[pyo3(signature = (use_cache=true, dependencies=None, track_runtime_dependencies=false, serialisable=false))]
    fn new(
        py: Python<'_>,
        use_cache: bool,
        dependencies: Option<&Bound<'_, PyAny>>,
        track_runtime_dependencies: bool,
        serialisable: bool,
    ) -> PyResult<Self> {
        let parsed_deps = if let Some(list) = dependencies {
            Some(parse_dependencies(py, list)?)
        } else {
            None
        };
        return Ok(Self {
            use_cache,
            dependencies: parsed_deps,
            track_runtime_dependencies,
            serialisable,
        });
    }

    fn __call__(&self, py: Python<'_>, func: Py<PyAny>) -> PyResult<DependencyCacheDecorator> {
        let method_name: String = func.getattr(py, "__name__")?.extract(py)?;
        let empty_args = PyTuple::empty(py);
        let ast_dependencies;
        let dependencies: &Vec<(String, Py<PyDict>)> = match &self.dependencies {
            None => {
                ast_dependencies = ast_inspect_method_dependencies(py, &func)?;
                &ast_dependencies
            }
            Some(deps) => deps,
        };
        let hashed_dependencies: Vec<(isize, Py<PyTuple>)> = dependencies
            .iter()
            .map(|(method_name, kwargs)| {
                let (hash, args) = normalise_function_signature_and_hash(
                    py,
                    method_name,
                    None,
                    &empty_args,
                    Some(kwargs.bind(py)),
                )?;
                Ok((hash, args.unbind()))
            })
            .collect::<PyResult<Vec<_>>>()?;
        if self.serialisable {
            validate_self_only_method(py, func.bind(py))?;
        }
        return Ok(DependencyCacheDecorator {
            func,
            use_cache: self.use_cache,
            dependencies: hashed_dependencies,
            method_name,
            track_runtime_dependencies: self.track_runtime_dependencies,
            serialisable: self.serialisable,
        });
    }
}
