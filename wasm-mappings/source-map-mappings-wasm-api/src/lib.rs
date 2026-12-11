//! The public JS API to the `source-map-mappings` crate.
//!
//! This is a `wasm-bindgen` module. JS obtains a `Mappings` handle from
//! `parseMappings`, queries it, and calls `free()` on it when finished.
//!
//! The iteration methods (`byGeneratedLocation`, `byOriginalLocation`) take a
//! `MappingCallback` -- a JS function invoked once per mapping with a flat list
//! of primitives. Passing the callback per-call (rather than as a single
//! module-level import) is what lets JS avoid maintaining a stack of
//! "currently active" callbacks.
//!
//! The point queries (`originalLocationFor`, `generatedLocationFor`,
//! `allGeneratedLocationsFor`) instead write their results into a buffer owned
//! by the `Mappings` handle and return a pointer to it, so that a query makes
//! no calls from wasm back into JS. See `RESULT_STRIDE` for the layout; JS
//! reads it through a `Uint32Array` over `wasmMemory().buffer`.

#![deny(missing_docs)]

extern crate source_map_mappings;
extern crate wasm_bindgen;

use source_map_mappings::{Bias, Mapping};
use std::process;
use wasm_bindgen::prelude::*;

#[cfg(feature = "profiling")]
mod observer {
    use wasm_bindgen::prelude::*;

    #[wasm_bindgen]
    extern "C" {
        #[wasm_bindgen(js_namespace = console)]
        fn time(label: &str);
        #[wasm_bindgen(js_namespace = console, js_name = timeEnd)]
        fn time_end(label: &str);
    }

    macro_rules! define_raii_observer {
        ( $name:ident , $label:expr ) => {
            #[derive(Debug)]
            pub struct $name;

            impl Default for $name {
                #[inline]
                fn default() -> $name {
                    time($label);
                    $name
                }
            }

            impl Drop for $name {
                #[inline]
                fn drop(&mut self) {
                    time_end($label);
                }
            }
        };
    }

    define_raii_observer!(ParseMappings, "parse_mappings");
    define_raii_observer!(SortByOriginalLocation, "sort_by_original_location");
    define_raii_observer!(SortByGeneratedLocation, "sort_by_generated_location");
    define_raii_observer!(ComputeColumnSpans, "compute_column_spans");
    define_raii_observer!(OriginalLocationFor, "original_location_for");
    define_raii_observer!(GeneratedLocationFor, "generated_location_for");
    define_raii_observer!(AllGeneratedLocationsFor, "all_generated_locations_for");

    #[derive(Debug, Default)]
    pub struct Observer;

    impl source_map_mappings::Observer for Observer {
        type ParseMappings = ParseMappings;
        type SortByOriginalLocation = SortByOriginalLocation;
        type SortByGeneratedLocation = SortByGeneratedLocation;
        type ComputeColumnSpans = ComputeColumnSpans;
        type OriginalLocationFor = OriginalLocationFor;
        type GeneratedLocationFor = GeneratedLocationFor;
        type AllGeneratedLocationsFor = AllGeneratedLocationsFor;
    }
}

#[cfg(not(feature = "profiling"))]
mod observer {
    /// No-op observer used when the `profiling` feature is disabled.
    pub type Observer = ();
}

use observer::Observer;

#[wasm_bindgen]
extern "C" {
    /// A JS function invoked once per mapping.
    pub type MappingCallback;

    /// Invoke the callback with a single mapping.
    ///
    /// `last_generated_column` is only meaningful when
    /// `has_last_generated_column`; `source`, `original_line` and
    /// `original_column` only when `has_original`; `name` only when
    /// `has_name`.
    #[wasm_bindgen(method, js_name = call)]
    fn invoke(
        this: &MappingCallback,
        ctx: &JsValue,
        generated_line: u32,
        generated_column: u32,
        has_last_generated_column: bool,
        last_generated_column: u32,
        has_original: bool,
        source: u32,
        original_line: u32,
        original_column: u32,
        has_name: bool,
        name: u32,
    );
}

#[inline]
fn emit(cb: &MappingCallback, mapping: &Mapping) {
    let (has_last_generated_column, last_generated_column) =
        match mapping.last_generated_column {
            Some(c) => (true, c),
            None => (false, 0),
        };

    let (has_original, source, original_line, original_column, has_name, name) =
        match mapping.original.as_ref() {
            Some(original) => {
                let (has_name, name) = match original.name {
                    Some(name) => (true, name),
                    None => (false, 0),
                };
                (
                    true,
                    original.source,
                    original.original_line,
                    original.original_column,
                    has_name,
                    name,
                )
            }
            None => (false, 0, 0, 0, false, 0),
        };

    cb.invoke(
        &JsValue::NULL,
        mapping.generated_line,
        mapping.generated_column,
        has_last_generated_column,
        last_generated_column,
        has_original,
        source,
        original_line,
        original_column,
        has_name,
        name,
    )
}

/// Number of `u32` words each mapping takes in a query's result buffer.
///
/// The buffer starts with one word holding the number of mappings, followed by
/// that many records of these words:
///
/// | index | field                                      |
/// | ----- | ------------------------------------------ |
/// | 0     | generated line                             |
/// | 1     | generated column                           |
/// | 2     | last generated column (exclusive)          |
/// | 3     | source index                               |
/// | 4     | original line                              |
/// | 5     | original column                            |
/// | 6     | name index                                 |
/// | 7     | flags: `RESULT_HAS_LAST_GENERATED_COLUMN`, |
/// |       | `RESULT_HAS_ORIGINAL`, `RESULT_HAS_NAME`   |
///
/// Fields whose flag is not set are 0. Keep in sync with `lib/wasm.js`.
const RESULT_STRIDE: usize = 8;
const RESULT_HAS_LAST_GENERATED_COLUMN: u32 = 1;
const RESULT_HAS_ORIGINAL: u32 = 2;
const RESULT_HAS_NAME: u32 = 4;

#[inline]
fn push_result(results: &mut Vec<u32>, mapping: &Mapping) {
    let mut flags = 0;
    let last_generated_column = match mapping.last_generated_column {
        Some(c) => {
            flags |= RESULT_HAS_LAST_GENERATED_COLUMN;
            c
        }
        None => 0,
    };
    let (source, original_line, original_column, name) = match mapping.original.as_ref() {
        Some(original) => {
            flags |= RESULT_HAS_ORIGINAL;
            let name = match original.name {
                Some(name) => {
                    flags |= RESULT_HAS_NAME;
                    name
                }
                None => 0,
            };
            (
                original.source,
                original.original_line,
                original.original_column,
                name,
            )
        }
        None => (0, 0, 0, 0),
    };
    results.extend_from_slice(&[
        mapping.generated_line,
        mapping.generated_column,
        last_generated_column,
        source,
        original_line,
        original_column,
        name,
        flags,
    ]);
}

/// Reset `results` to hold zero mappings.
#[inline]
fn begin_results(results: &mut Vec<u32>) {
    results.clear();
    results.push(0);
}

/// Store the mapping count and return the buffer's address.
#[inline]
fn finish_results(results: &mut Vec<u32>) -> u32 {
    results[0] = ((results.len() - 1) / RESULT_STRIDE) as u32;
    results.as_ptr() as usize as u32
}

/// The module's `WebAssembly.Memory`, for reading query results.
#[wasm_bindgen(js_name = wasmMemory)]
pub fn wasm_memory() -> JsValue {
    wasm_bindgen::memory()
}

#[inline]
fn u32_to_bias(bias: u32) -> Bias {
    match bias {
        1 => Bias::GreatestLowerBound,
        2 => Bias::LeastUpperBound,
        otherwise => {
            if cfg!(debug_assertions) {
                panic!(
                    "Invalid `Bias = {}`; must be `Bias::GreatestLowerBound = {}` or \
                     `Bias::LeastUpperBound = {}`",
                    otherwise,
                    Bias::GreatestLowerBound as u32,
                    Bias::LeastUpperBound as u32,
                )
            } else {
                process::abort()
            }
        }
    }
}

/// A parsed `mappings` string, ready to be queried.
///
/// JS owns this handle and must call `free()` on it when finished.
#[wasm_bindgen]
#[derive(Debug)]
pub struct Mappings {
    inner: source_map_mappings::Mappings<Observer>,
    /// Result buffer of the last point query; see `RESULT_STRIDE`.
    results: Vec<u32>,
}

/// Parse a source map's `mappings` string.
///
/// On failure, rejects with the numeric `source_map_mappings::Error` code.
/// Replaces the old `allocate_mappings` / `parse_mappings` / `get_last_error`
/// trio: `wasm-bindgen` copies the string into wasm memory itself, so JS no
/// longer has to hand-manage a buffer.
#[wasm_bindgen(js_name = parseMappings)]
pub fn parse_mappings(mappings: &str) -> Result<Mappings, JsValue> {
    source_map_mappings::parse_mappings(mappings.as_bytes())
        .map(|inner| Mappings {
            inner,
            results: Vec::new(),
        })
        .map_err(|e| JsValue::from(e as u32))
}

#[wasm_bindgen]
impl Mappings {
    /// Invoke `cb` on each mapping, in order of generated location.
    #[wasm_bindgen(js_name = byGeneratedLocation)]
    pub fn by_generated_location(&mut self, cb: &MappingCallback) {
        for m in self.inner.by_generated_location().iter() {
            emit(cb, m);
        }
    }

    /// Invoke `cb` on each mapping that has original location information, in
    /// order of original location.
    #[wasm_bindgen(js_name = byOriginalLocation)]
    pub fn by_original_location(&mut self, cb: &MappingCallback) {
        for m in self.inner.by_original_location() {
            emit(cb, m);
        }
    }

    /// Compute column spans for the mappings.
    #[wasm_bindgen(js_name = computeColumnSpans)]
    pub fn compute_column_spans(&mut self) {
        self.inner.compute_column_spans();
    }

    /// Find the mapping for the given generated location, if any exists.
    ///
    /// Returns the address of the result buffer, holding zero or one mapping.
    #[wasm_bindgen(js_name = originalLocationFor)]
    pub fn original_location_for(
        &mut self,
        generated_line: u32,
        generated_column: u32,
        bias: u32,
    ) -> u32 {
        begin_results(&mut self.results);
        if let Some(m) =
            self.inner
                .original_location_for(generated_line, generated_column, u32_to_bias(bias))
        {
            push_result(&mut self.results, m);
        }
        finish_results(&mut self.results)
    }

    /// Find the mapping for the given original location, if any exists.
    ///
    /// Returns the address of the result buffer, holding zero or one mapping.
    #[wasm_bindgen(js_name = generatedLocationFor)]
    pub fn generated_location_for(
        &mut self,
        source: u32,
        original_line: u32,
        original_column: u32,
        bias: u32,
    ) -> u32 {
        begin_results(&mut self.results);
        if let Some(m) = self.inner.generated_location_for(
            source,
            original_line,
            original_column,
            u32_to_bias(bias),
        ) {
            push_result(&mut self.results, m);
        }
        finish_results(&mut self.results)
    }

    /// Find all mappings for the given original location.
    ///
    /// Returns the address of the result buffer, holding every match.
    ///
    /// When `has_original_column` is false, `original_column` is ignored and
    /// every mapping with a matching source and original line is yielded.
    #[wasm_bindgen(js_name = allGeneratedLocationsFor)]
    pub fn all_generated_locations_for(
        &mut self,
        source: u32,
        original_line: u32,
        has_original_column: bool,
        original_column: u32,
    ) -> u32 {
        let original_column = if has_original_column {
            Some(original_column)
        } else {
            None
        };

        begin_results(&mut self.results);
        for m in self
            .inner
            .all_generated_locations_for(source, original_line, original_column)
        {
            push_result(&mut self.results, m);
        }
        finish_results(&mut self.results)
    }
}
