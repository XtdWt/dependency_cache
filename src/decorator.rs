use pyo3::exceptions::{PyTypeError, PyValueError};
use pyo3::prelude::*;
use pyo3::types::{PyDict, PyTuple};

use crate::dependency_cache_base::DependencyCacheBase;
use crate::py_introspection_utils::{normalise_function_signature_and_hash, function_only_takes_self};

#[pyclass]
pub struct DependencyCacheDecorator {
    pub func: Py<PyAny>,
    pub use_cache: bool,
    pub dependencies: Vec<(isize, Py<PyTuple>)>,
    pub method_name: String,
    pub track_runtime_dependencies: bool,
    pub serialisable: bool,
}


#[pymethods]
impl DependencyCacheDecorator {
    fn __set__(&self, _obj: Py<PyAny>, _value: Py<PyAny>) -> PyResult<()> {
        return Err(PyTypeError::new_err("Cannot assign to decorated method"));
    }

    #[getter]
    fn __name__(&self) -> &str {
        return &self.method_name;
    }

    #[getter]
    fn __qualname__(&self) -> &str {
        return &self.method_name;
    }

    fn __get__(
        slf: &Bound<'_, Self>,
        obj: Bound<'_, PyAny>,
        _objtype: Bound<'_, PyAny>,
    ) -> PyResult<Py<PyAny>> {
        let py = slf.py();

        if obj.is_none() {
            return Ok(slf.clone().into_any().unbind());
        }

        let bound_decorator: Py<PyAny> = {
            let this = slf.borrow();

            if this.dependencies.is_empty() {
                slf.clone().into_any().unbind()
            } else {
                let func = this.func.bind(py);
                let is_simple_static_dependencies = function_only_takes_self(py, func)
                    && obj.cast::<DependencyCacheBase>().is_ok();

                let remaining: Vec<(isize, Py<PyTuple>)> = if is_simple_static_dependencies {
                    let base = obj.cast::<DependencyCacheBase>().unwrap();
                    let args = PyTuple::empty(py);
                    let (hash, metadata) = normalise_function_signature_and_hash(
                        py,
                        &this.method_name,
                        None,
                        &args,
                        None,
                    )?;
                    let key = base
                        .try_borrow_mut()?
                        .metadata_hash_manager
                        .create_cache_key(py, hash, metadata.unbind())?;

                    let mut dependency_keys = Vec::with_capacity(this.dependencies.len());
                    for (dep_hash, dep_metadata) in &this.dependencies {
                        let dep_key = base
                            .borrow_mut()
                            .metadata_hash_manager
                            .create_cache_key(py, *dep_hash, dep_metadata.clone_ref(py))?;
                        dependency_keys.push(dep_key);
                    }
                    base.borrow_mut()
                        .add_children_dependencies(key, dependency_keys);
                    Vec::new()
                } else {
                    this.dependencies
                        .iter()
                        .map(|(h, p)| (*h, p.clone_ref(py)))
                        .collect()
                };
                Py::new(
                    py,
                    DependencyCacheDecorator {
                        func: this.func.clone_ref(py),
                        use_cache: this.use_cache,
                        dependencies: remaining,
                        method_name: this.method_name.clone(),
                        track_runtime_dependencies: this.track_runtime_dependencies,
                        serialisable: this.serialisable,
                    },
                )?
                .into_any()
            }
        };

        let bound_method = py
            .import("types")?
            .getattr("MethodType")?
            .call1((bound_decorator, obj))?;
        Ok(bound_method.unbind())
    }

    #[pyo3(signature = (*args, **kwargs))]
    fn __call__(
        &self,
        py: Python<'_>,
        args: Py<PyTuple>,
        kwargs: Option<Py<PyDict>>,
    ) -> PyResult<Py<PyAny>> {
        let args = args.bind(py);
        let kwargs = kwargs.as_ref().map(|k| k.bind(py));
        if args.is_empty() {
            return Err(PyValueError::new_err(
                "dependency_cached can only be used as an instance method decorator",
            ));
        }

        let instance = args.get_item(0)?;
        let base = instance.cast::<DependencyCacheBase>().map_err(|_| {
            PyTypeError::new_err(
                "The decorated method's class must inherit from DependencyCacheBase",
            )
        })?;

        let func = self.func.bind(py);
        let (hash, metadata) = normalise_function_signature_and_hash(py, &self.method_name, Some(func), args, kwargs)?;

        // objects cannot pass themselves as an argument as the cache will trigger already borrowed error
        let key = base.try_borrow_mut()?.metadata_hash_manager.create_cache_key(py, hash, metadata.unbind())?;

        // 1. add/check child dependencies
        let mut dependency_keys = Vec::with_capacity(self.dependencies.len());
        if !self.dependencies.is_empty() {
            for (hash, metadata) in &self.dependencies {
                let dependency_key = base.borrow_mut()
                    .metadata_hash_manager
                    .create_cache_key(py, *hash, metadata.clone_ref(py))?;
                dependency_keys.push(dependency_key);
            }
        }
        base.borrow_mut()
            .add_children_dependencies(key, dependency_keys);

        // 2. add/check parent dependencies, push function stack
        let parent_status = base.borrow().current_call_stack_top();
        if let Some((parent, parent_use_runtime_deps)) = parent_status {
            if parent_use_runtime_deps {
                base.borrow_mut().add_parent_dependency(parent, key);
            }
        }
        base.borrow_mut().push_call_stack(key, self.track_runtime_dependencies);

        let outcome = (|| -> PyResult<Py<PyAny>> {
            // 3. check cache for value
            let cached = base.borrow().get_cached_value_by_key(py, key);
            if let Some(cached) = cached {
                return Ok(cached);
            }

            // 4. run function
            let result = func.call(args, kwargs)?.unbind();

            // 5. validate current, set cache and pop function stack
            base.borrow_mut()
                .validate_current_method(key, self.use_cache);
            base.borrow_mut()
                .set_cached_value_by_key(key, result.clone_ref(py));
            Ok(result)
        })();

        base.borrow_mut().pop_call_stack();

        return outcome;
    }
}
