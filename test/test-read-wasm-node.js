"use strict";

const fs = require("fs");
const os = require("os");
const path = require("path");
const vm = require("vm");

exports["test Node uses supplied Wasm bytes when the adjacent file is absent"] =
  async function (assert) {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), "source-map-wasm-"));
    const lib = path.join(__dirname, "../lib");
    try {
      fs.copyFileSync(
        path.join(__dirname, "../package.json"),
        path.join(root, "package.json")
      );
      fs.cpSync(lib, path.join(root, "lib"), {
        recursive: true,
        filter: src => path.basename(src) !== "mappings.wasm",
      });
      const { SourceMapConsumer } = require(path.join(
        root,
        "lib/source-map-consumer.js"
      ));
      const bytes = fs.readFileSync(path.join(lib, "mappings.wasm"));
      const buffer = vm.runInNewContext("Uint8Array.from(bytes).buffer", {
        bytes,
      });
      SourceMapConsumer.initialize({ "lib/mappings.wasm": buffer });
      await SourceMapConsumer.with(
        { version: 3, sources: ["original.js"], names: [], mappings: "CAIG" },
        null,
        consumer => {
          const original = consumer.originalPositionFor({ line: 1, column: 1 });
          assert.strictEqual(original.source, "original.js");
          assert.strictEqual(original.line, 5);
          assert.strictEqual(original.column, 3);
        }
      );
    } finally {
      fs.rmSync(root, { recursive: true, force: true });
    }
  };
