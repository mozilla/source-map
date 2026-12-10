const readWasm = require("../lib/read-wasm");

/**
 * Provide the JIT with a nice shape / hidden class.
 */
function Mapping() {
  this.generatedLine = 0;
  this.generatedColumn = 0;
  this.lastGeneratedColumn = null;
  this.source = null;
  this.originalLine = null;
  this.originalColumn = null;
  this.name = null;
}

/**
 * Wrap a `mapping => {}` callback in the flat-argument form the wasm module
 * invokes. Building the `Mapping` here (rather than in Rust) keeps every
 * mapping on a single hidden class.
 */
// An exception thrown by a mapping callback must not unwind through wasm frames:
// wasm-bindgen would never release its borrow of the `Mappings` object, which
// could then no longer be freed. Callbacks record the first error instead,
// and callers rethrow it once the wasm call returned.
let pendingCallbackError = null;
let hasPendingCallbackError = false;

function rethrowCallbackError() {
  if (hasPendingCallbackError) {
    const error = pendingCallbackError;
    pendingCallbackError = null;
    hasPendingCallbackError = false;
    throw error;
  }
}

function mappingCallback(callback) {
  return function (
    generatedLine,
    generatedColumn,

    hasLastGeneratedColumn,
    lastGeneratedColumn,

    hasOriginal,
    source,
    originalLine,
    originalColumn,

    hasName,
    name
  ) {
    if (hasPendingCallbackError) {
      return;
    }
    const mapping = new Mapping();
    // JS uses 1-based line numbers, wasm uses 0-based.
    mapping.generatedLine = generatedLine + 1;
    mapping.generatedColumn = generatedColumn;

    if (hasLastGeneratedColumn) {
      // JS uses inclusive last generated column, wasm uses exclusive.
      mapping.lastGeneratedColumn = lastGeneratedColumn - 1;
    }

    if (hasOriginal) {
      mapping.source = source;
      // JS uses 1-based line numbers, wasm uses 0-based.
      mapping.originalLine = originalLine + 1;
      mapping.originalColumn = originalColumn;

      if (hasName) {
        mapping.name = name;
      }
    }

    try {
      callback(mapping);
    } catch (e) {
      pendingCallbackError = e;
      hasPendingCallbackError = true;
    }
  };
}

/*
 * Layout of the result buffer that the point queries (`originalLocationFor`,
 * `generatedLocationFor`, `allGeneratedLocationsFor`) return the address of.
 * Word 0 holds the number of mappings, followed by `RESULT_STRIDE` words per
 * mapping. Keep in sync with `RESULT_STRIDE` in
 * wasm-mappings/source-map-mappings-wasm-api/src/lib.rs.
 */
const RESULT_STRIDE = 8;
const RESULT_GENERATED_LINE = 0;
const RESULT_GENERATED_COLUMN = 1;
const RESULT_LAST_GENERATED_COLUMN = 2;
const RESULT_SOURCE = 3;
const RESULT_ORIGINAL_LINE = 4;
const RESULT_ORIGINAL_COLUMN = 5;
const RESULT_NAME = 6;
const RESULT_FLAGS = 7;
const RESULT_HAS_LAST_GENERATED_COLUMN = 1;
const RESULT_HAS_ORIGINAL = 2;
const RESULT_HAS_NAME = 4;

let resultsGlue = null;
let resultsView = null;

/**
 * Return a `Uint32Array` over the wasm memory of `glue`, for reading query
 * results. Growing the memory detaches the old view (its length drops to 0),
 * in which case a new one is created.
 */
function getResultsView(glue) {
  if (resultsGlue !== glue || resultsView.length === 0) {
    resultsGlue = glue;
    resultsView = new Uint32Array(glue.wasmMemory().buffer);
  }
  return resultsView;
}

let cachedWasm = null;

module.exports = function wasm() {
  if (cachedWasm) {
    return cachedWasm;
  }

  cachedWasm = readWasm().then(null, e => {
    cachedWasm = null;
    throw e;
  });

  return cachedWasm;
};

module.exports.mappingCallback = mappingCallback;
module.exports.rethrowCallbackError = rethrowCallbackError;
module.exports.getResultsView = getResultsView;
module.exports.RESULT_STRIDE = RESULT_STRIDE;
module.exports.RESULT_GENERATED_LINE = RESULT_GENERATED_LINE;
module.exports.RESULT_GENERATED_COLUMN = RESULT_GENERATED_COLUMN;
module.exports.RESULT_LAST_GENERATED_COLUMN = RESULT_LAST_GENERATED_COLUMN;
module.exports.RESULT_SOURCE = RESULT_SOURCE;
module.exports.RESULT_ORIGINAL_LINE = RESULT_ORIGINAL_LINE;
module.exports.RESULT_ORIGINAL_COLUMN = RESULT_ORIGINAL_COLUMN;
module.exports.RESULT_NAME = RESULT_NAME;
module.exports.RESULT_FLAGS = RESULT_FLAGS;
module.exports.RESULT_HAS_LAST_GENERATED_COLUMN =
  RESULT_HAS_LAST_GENERATED_COLUMN;
module.exports.RESULT_HAS_ORIGINAL = RESULT_HAS_ORIGINAL;
module.exports.RESULT_HAS_NAME = RESULT_HAS_NAME;
