use pyo3::prelude::*;
use pyo3::types::{PyDict, PyTuple, PyString, PySet, PyType};
use pyo3::exceptions::{PyKeyError, PyRuntimeError, PyValueError};

use rand::rng;
use rand::seq::SliceRandom;

use std::collections::HashSet;

use crate::dependency_graph::{MethodDependencyGraph, ValidationState};
use crate::py_introspection_utils::{normalise_function_signature_and_hash, validate_self_only_method};
use crate::decorator::DependencyCacheDecorator;
use crate::metadata_hash_manager::{CacheKey, MetadataHashManager};


pub struct CacheLayer {
    pub cache: Vec<Option<Py<PyAny>>>,
    pub graph_snapshot: MethodDependencyGraph,  //TODO: maybe less expensive way to handling graph snapshot...
}


#[inline]
fn set_cache_value(cache: &mut Vec<Option<Py<PyAny>>>, key: usize, value: Py<PyAny>) {
    if key >= cache.len() {
        cache.resize_with(key + 1, || None);
    }
    cache[key] = Some(value);
}


#[pyclass(subclass)]
pub struct DependencyCacheBase {
    pub cache: Vec<Option<Py<PyAny>>>,
    pub method_dependency_graph: MethodDependencyGraph,
    pub metadata_hash_manager: MetadataHashManager,
    pub call_stack: Vec<(CacheKey, bool)>,
    pub cache_stack: Vec<CacheLayer>,
}

impl DependencyCacheBase {

    pub fn set_cached_value_by_key(&mut self, key: CacheKey, value: Py<PyAny>) {
        if !self.method_dependency_graph.is_valid(key) {
            return ();
        }
        if let Some(layer) = self.cache_stack.last_mut() {
            set_cache_value(&mut layer.cache, key, value);
        } else {
            set_cache_value(&mut self.cache, key, value);
        };
    }

    pub fn validate_current_method(&mut self, key: CacheKey, use_cache: bool) {
        if !use_cache {
            self.method_dependency_graph.permanently_invalidate(key);
        }

        let child_validation_states: Vec<CacheKey> = self.method_dependency_graph.list_child_methods(&key);

        let mut new_state = ValidationState::Valid;

            for child_state in &child_validation_states {
                match self.method_dependency_graph.get_method_state_as_enum(child_state) {
                    ValidationState::PermanentlyInvalid => {
                        new_state = ValidationState::PermanentlyInvalid;
                        break;
                    }
                    ValidationState::Invalid => {new_state = ValidationState::Invalid;}
                    ValidationState::Valid => {}
                }
            }

            match new_state {
                ValidationState::PermanentlyInvalid => {
                    self.method_dependency_graph.permanently_invalidate(key);
                }
                ValidationState::Invalid => {
                    self.method_dependency_graph.temporarily_invalidate(key);
                }
                ValidationState::Valid => {
                    self.method_dependency_graph.validate(key);
                }
            }
        }

    pub fn current_call_stack_top(&self) -> Option<(CacheKey, bool)> {
        return self.call_stack.last().cloned();
    }

    pub fn push_call_stack(&mut self, key: CacheKey, add_parent_dependencies: bool) {
        self.call_stack.push((key, add_parent_dependencies));
    }

    pub fn pop_call_stack(&mut self) {
        self.call_stack.pop();
    }

    pub fn add_parent_dependency(&mut self, key: CacheKey, dependency: CacheKey) {
        self.method_dependency_graph
            .add_parent_dependency(key, vec![dependency]);
    }

    pub fn add_children_dependencies(&mut self, key: CacheKey, dependency: Vec<CacheKey>) {
        self.method_dependency_graph
            .add_children_dependency(key, dependency);
    }

    pub fn get_cached_value_by_key(&self, py: Python<'_>, key: CacheKey) -> Option<Py<PyAny>> {
        if self.method_dependency_graph.is_valid(key) {
            if let Some(temp_cache_value) = self.get_from_temporary_cache(py, key) {
                return Some(temp_cache_value);
            }
            return self.cache.get(key).and_then(|obj| obj.as_ref().map(|v| v.clone_ref(py)));
        }
        return None;
    }

    pub fn create_key(&mut self, py: Python<'_>, method_name: &str, args: &Option<Py<PyTuple>>, kwargs: &Option<Py<PyDict>>) -> PyResult<CacheKey> {
        let bound_args = match args {
            Some(a) => a.bind(py).clone(),
            None    => PyTuple::empty(py),
        };
        let kwargs_bound = kwargs.as_ref().map(|k| k.bind(py));
        let (hash, sig) = normalise_function_signature_and_hash(py, method_name, None, &bound_args, kwargs_bound)?;
        let key = self.metadata_hash_manager.create_cache_key(py, hash, sig.unbind());
        return key;
    }

    pub fn create_key_with_hash(&mut self, py: Python<'_>, hash: isize, sig: Py<PyTuple>) -> PyResult<CacheKey> {
        return self.metadata_hash_manager.create_cache_key(py, hash, sig);
    }

    pub fn get_key(&mut self, py: Python<'_>, method_name: &str, kwargs: &Option<Py<PyDict>>) -> PyResult<CacheKey> {
        let empty_args = PyTuple::empty(py);
        let kwargs_bound = kwargs.as_ref().map(|k| k.bind(py));
        let (hash, sig) = normalise_function_signature_and_hash(py, method_name, None, &empty_args, kwargs_bound)?;
        let key = self.metadata_hash_manager.get_cache_key(py, &hash, &sig);
        return key;
    }

    pub fn push_cache_stack(&mut self) {
        return self.cache_stack.push(CacheLayer {
                cache: Vec::new(),
                graph_snapshot: self.method_dependency_graph.clone(),
            });
    }

    pub fn pop_cache_stack(&mut self) -> PyResult<()> {
        let layer = self
            .cache_stack
            .pop()
            .ok_or_else(|| PyRuntimeError::new_err("Attempted to remove non existant layer"))?;

        self.method_dependency_graph = layer.graph_snapshot;
        return Ok(());
    }

    pub fn get_from_temporary_cache(&self, py: Python<'_>, key: CacheKey) -> Option<Py<PyAny>> {
        for layer in self.cache_stack.iter().rev() {
            if let Some(Some(v)) = layer.cache.get(key) {
                return Some(v.clone_ref(py));
            }
        }
        return None;
    }

    pub fn contains_cached_value(&self, key: CacheKey) -> bool {
        if !self.method_dependency_graph.is_valid(key) {
            return false;
        }
        return self.cache_stack
            .iter()
            .rev()
            .any(|layer| layer.cache.get(key).is_some_and(|obj| obj.is_some()))
            || self.cache.get(key).is_some_and(|obj| obj.is_some());
    }

    pub fn remove_cached_value(&mut self, key: CacheKey) -> Option<Py<PyAny>> {
        for layer in self.cache_stack.iter_mut().rev() {
            if let Some(opt) = layer.cache.get_mut(key) {
                if let Some(v) = opt.take() {
                    return Some(v);
                }
            }
        }
        if let Some(opt) = self.cache.get_mut(key) {
            return opt.take();
        }
        return None;
    }

    pub fn effective_cache(&self) -> Vec<(CacheKey, &Py<PyAny>)> {
        let max_len = self
            .cache_stack
            .iter()
            .map(|l| l.cache.len())
            .chain(std::iter::once(self.cache.len()))
            .max()
            .unwrap_or(0);

        let mut result = Vec::new();
        for i in 0..max_len {
            let mut value: Option<&Py<PyAny>> =
                self.cache.get(i).and_then(|opt| opt.as_ref());

            for layer in &self.cache_stack {
                if let Some(Some(v)) = layer.cache.get(i) {
                    value = Some(v);
                }
            }

            if let Some(v) = value {
                result.push((i, v));
            }
        }
        return result;
    }

    pub fn clear_effective_cache(&mut self) -> () {
        let mut removed_keys: HashSet<CacheKey> = HashSet::new();

        for layer in self.cache_stack.iter_mut() {
            for (i, obj) in layer.cache.iter_mut().enumerate() {
                if obj.is_some() {
                    *obj = None;
                    removed_keys.insert(i);
                }
            }
        }
        for (i, obj) in self.cache.iter_mut().enumerate() {
            if obj.is_some() {
                *obj = None;
                removed_keys.insert(i);
            }
        }

        if removed_keys.is_empty() {
            self.method_dependency_graph.invalidate_all();
        } else {
            for key in removed_keys {
                self.method_dependency_graph.temporarily_invalidate(key);
            }
        }
    }
}

#[pymethods]
impl DependencyCacheBase {
    #[new]
    #[pyo3(signature = (*_args, **_kwargs))]
    fn new(_args: &Bound<'_, PyTuple>, _kwargs: Option<&Bound<'_, PyDict>>) -> Self {
        return Self {
            cache: Vec::new(),
            method_dependency_graph: MethodDependencyGraph::new(),
            metadata_hash_manager: MetadataHashManager::new(),
            call_stack: Vec::new(),
            cache_stack: Vec::new(),
        };
    }

    #[pyo3(signature = (*_args, **_kwargs))]
    fn __init__(
        slf: &Bound<'_, Self>,
        _args: &Bound<'_, PyTuple>,
        _kwargs: Option<&Bound<'_, PyDict>>,
    ) -> PyResult<()> {
        let mut visited: HashSet<String> = HashSet::new();
        let mut decorated: Vec<String> = Vec::new();

        for klass in slf.get_type().mro().iter() {
            let items = klass.getattr("__dict__")?.call_method0("items")?;
            for item in items.try_iter()? {
                let (name, value): (String, Bound<'_, PyAny>) = item?.extract()?;
                if !visited.insert(name.clone()) {
                    continue;
                }
                if value.is_instance_of::<DependencyCacheDecorator>() {
                    decorated.push(name);
                }
            }
        }

        for name in decorated {
            // get __get__
            let _ = slf.getattr(name.as_str());
        }
        Ok(())
    }

    #[pyo3(signature = (method_name, strict=true, **kwargs))]
    pub fn get_cached_value(
        &mut self,
        py: Python<'_>,
        method_name: String,
        strict: bool,
        kwargs: Option<Py<PyDict>>,
    ) -> PyResult<Option<Py<PyAny>>> {
        let key = self.get_key(py, &method_name, &kwargs)?;

        if let Some(value) = self.get_cached_value_by_key(py, key) {
            return Ok(Some(value));
        }

        if strict {
            return Err(PyKeyError::new_err(format!(
                "Cannot get cached value for '{method_name}'"
            )));
        };
        return Ok(None);
    }

    #[pyo3(signature = (method_name, **kwargs))]
    pub fn is_cached(
        &mut self,
        py: Python<'_>,
        method_name: String,
        kwargs: Option<Py<PyDict>>,
    ) -> PyResult<bool> {
        let key = self.get_key(py, &method_name, &kwargs)?;
        return Ok(self.contains_cached_value(key));
    }


    #[pyo3(signature = (method_name, value, must_contain=true, **kwargs))]
    pub fn update_cached_value(
        &mut self,
        py: Python<'_>,
        method_name: String,
        value: Py<PyAny>,
        must_contain: bool,
        kwargs: Option<Py<PyDict>>,
    ) -> PyResult<()> {
        let key = self.get_key(py, &method_name, &kwargs)?;

        if must_contain && !self.contains_cached_value(key) {
            return Err(PyKeyError::new_err(format!(
                "Cannot update cached value for '{method_name}'"
            )));
        };
        self.set_cached_value_by_key(key, value);
        self.method_dependency_graph.temporarily_invalidate(key);
        self.method_dependency_graph.validate(key);
        return Ok(());
    }

    pub fn clear_cache(&mut self) {
        self.clear_effective_cache();
    }

    #[pyo3(signature = (method_name, **kwargs))]
    pub fn clear_cached_value(
        &mut self,
        py: Python<'_>,
        method_name: String,
        kwargs: Option<Py<PyDict>>,
    ) -> PyResult<()> {
        let key = self.get_key(py, &method_name, &kwargs)?;

        if self.remove_cached_value(key).is_none() {
            return Err(PyKeyError::new_err(format!(
                "Cannot clear cached value for '{method_name}'"
            )));
        }
        self.method_dependency_graph.temporarily_invalidate(key);
        return Ok(());
    }

    #[getter]
    pub fn get_cached_values<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        let dict = PyDict::new(py);
        let cache_state = self.effective_cache();
        for (key, value) in &cache_state {
            let Some(bound) = self.metadata_hash_manager.get_signature(py, key) else {
                continue;
            };

            let func_name: String = bound.get_item(0)?.extract()?;

            let args_item = bound.get_item(1)?;
            let normalized_args = args_item.cast::<PyTuple>()?;

            let key = if normalized_args.len() == 0 {
                PyString::new(py, &func_name).into_any()
            } else {
                bound.clone().into_any()
            };

            dict.set_item(key, value.clone_ref(py))?;
        }
        return Ok(dict);
    }

    #[getter]
    pub fn get_dependency_graph<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        let dict = PyDict::new(py);

        for (child_key, parent_keys) in &self.method_dependency_graph.clone_graph() {
            let Some(child_bound) = self.metadata_hash_manager.get_signature(py, child_key) else {
                continue;
            };

            let func_name: String = child_bound.get_item(0)?.extract()?;

            let args_item = child_bound.get_item(1)?;
            let normalized_args = args_item.cast::<PyTuple>()?;

            let child_key = if normalized_args.len() == 0 {
                PyString::new(py, &func_name).into_any()
            } else {
                child_bound.clone().into_any()
            };

            let mut parent_bounds = Vec::new();
            for parent_key in parent_keys {
                if let Some(bound) = self.metadata_hash_manager.get_signature(py, parent_key) {

                    let parent_name: String = bound.get_item(0)?.extract()?;
                    let parent_args_item = bound.get_item(1)?;
                    let parent_args = parent_args_item.cast::<PyTuple>()?;

                    let parent_key = if parent_args.len() == 0 {
                        PyString::new(py, &parent_name).into_any()
                    } else {
                        bound.clone().into_any()
                    };

                    parent_bounds.push(parent_key);
                }
            }

            let list = PySet::new(py, parent_bounds)?;
            dict.set_item(child_key, list)?;
        }
        return Ok(dict);
    }

    #[getter]
    pub fn get_validation_state<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        let dict = PyDict::new(py);
        for (key, state) in &self.method_dependency_graph.clone_state() {
            let Some(meta_bound) = self.metadata_hash_manager.get_signature(py, key) else {
                continue;
            };

            let func_name: String = meta_bound.get_item(0)?.extract()?;

            let args_item = meta_bound.get_item(1)?;
            let normalized_args = args_item.cast::<PyTuple>()?;

            let key = if normalized_args.len() == 0 {
                PyString::new(py, &func_name).into_any()
            } else {
                meta_bound.clone().into_any()
            };

            dict.set_item(key, state)?;
        }
        return Ok(dict);
    }

    #[pyo3(signature = (order=None))]
    pub fn dump_cache<'py>(slf: &Bound<'py, Self>, py: Python<'py>, order: Option<Vec<String>>) -> PyResult<Bound<'py, PyDict>> {
        let cls = slf.get_type();

        let mut visited = HashSet::new();
        let mut serialisable_methods = Vec::new();

        for mro_class in cls.mro().iter() {
            let mro_class: Bound<'_, PyType> = mro_class.extract()?;
            let namespace = mro_class.getattr("__dict__")?;

            let method_names = namespace.call_method0("items")?.try_iter()?;
            for method_name in method_names {
                let (name, value): (String, Bound<'_, PyAny>) = method_name?.extract()?;
                if name.starts_with("__") || !visited.insert(name.clone()) {
                    continue;
                }
                if let Ok(decorator) = value.cast::<DependencyCacheDecorator>() {
                    if decorator.borrow().serialisable {
                        serialisable_methods.push(name);
                    }
                }
            }
        }

        // methods from order first
        let mut ordered_methods = Vec::new();
        let mut remaining: HashSet<String> = serialisable_methods.into_iter().collect();
        if let Some(order_vec) = order {
            let mut seen = HashSet::new();
            for name in order_vec {
                if seen.insert(name.clone()) && remaining.remove(&name) {
                    ordered_methods.push(name);
                }
            }
        }
        // randomise for the rest of the methods
        let mut remaining_vec: Vec<String> = remaining.into_iter().collect();
        remaining_vec.shuffle(&mut rng());
        ordered_methods.extend(remaining_vec);

        let result = PyDict::new(py);
        for method_name in ordered_methods {
            let value = slf.call_method(&method_name, (), None)?;
            result.set_item(method_name, value)?;
        }

        return Ok(result);
    }

    #[pyo3(signature = (data, order=None))]
    pub fn load_cache<'py>(
        slf: &Bound<'_, Self>,
        py: Python<'py>,
        data: Bound<'py, PyDict>,
        order: Option<Vec<String>>,
    ) -> PyResult<()> {
        let all_keys: Vec<String> = data
            .keys()
            .into_iter()
            .map(|k| k.extract::<String>())
            .collect::<PyResult<Vec<_>>>()?;

        let class = slf.get_type();

        let load_method = |name: &str| -> PyResult<()> {
            let Some(loaded_value) = data.get_item(name)? else {
                return Ok(());
            };

            let method_attr = class.getattr(name)?;

            let decorator = method_attr
                .cast::<DependencyCacheDecorator>()
                .map_err(|_| {
                    PyValueError::new_err(format!(
                        "Method '{}' is not decorated with @dependency_cached",
                        name
                    ))
                })?;
            // scope borrow to prevent already borrowed error
            let underlying_func = {
                let d = decorator.borrow();
                if !d.serialisable {
                    return Err(PyValueError::new_err(format!(
                        "Method '{}' is not marked as serialisable",
                        name
                    )));
                }
                d.func.clone_ref(py)
            };

            validate_self_only_method(py, underlying_func.bind(py))?;

            let _ = slf.call_method(name, (), None)?;

            let mut base = slf.borrow_mut();
            let key = base.create_key(py, name, &None, &None)?;
            set_cache_value(base.cache.as_mut(), key, loaded_value.unbind());
            Ok(())
        };

        let mut loaded = HashSet::new();

        // methods from order first
        if let Some(order_vec) = order {
            for name in order_vec {
                if loaded.contains(&name) {
                    continue;
                }
                load_method(&name)?;
                loaded.insert(name.to_string());
            }
        }

        let mut remaining_keys: Vec<String> = all_keys
            .into_iter()
            .filter(|name| !loaded.contains(name))
            .collect();

        // randomise for the rest of the methods
        remaining_keys.shuffle(&mut rng());
        for name in remaining_keys {
            load_method(&name)?;
        }

        return Ok(());
    }
}
