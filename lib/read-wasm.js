"use strict";

// Note: This file is replaced with "read-wasm-browser.js" when this module is
// bundled with a packager that takes package.json#browser fields into account.

const { get: getArrayBufferByteLength } = Object.getOwnPropertyDescriptor(
  ArrayBuffer.prototype,
  "byteLength"
);
let mappingsWasm = null;

module.exports = function readWasm() {
  if (mappingsWasm) {
    const bytes = mappingsWasm;
    return import("./mappings-glue-browser.mjs").then(glue =>
      glue.default({ module_or_path: bytes }).then(() => glue)
    );
  }

  // The generated Node glue reads `mappings.wasm` off disk and instantiates it
  // itself, so requiring it lazily here is all the loading we need to do.
  return Promise.resolve(require("./mappings-glue.js"));
};

module.exports.initialize = input => {
  try {
    // The native getter also checks ArrayBuffers from other realms.
    getArrayBufferByteLength.call(input);
  } catch {
    console.debug(
      "SourceMapConsumer.initialize only accepts an ArrayBuffer when running in node.js"
    );
    return;
  }

  mappingsWasm = input;
};
