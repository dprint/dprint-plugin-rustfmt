// @ts-check
const assert = require("assert");
const createFromBuffer = require("@dprint/formatter").createFromBuffer;
const getBuffer = require("./index").getBuffer;

const formatter = createFromBuffer(getBuffer());
const result = formatter.formatText({
  filePath: "main.rs",
  fileText: "fn main(){println!(\"hello\");}",
});

assert.strictEqual(result, "fn main() {\n    println!(\"hello\");\n}\n");

assert.throws(
  () => formatter.formatText({ filePath: "main.rs", fileText: "fn main() {\n    let x = ;\n}\n" }),
  /expected expression, found `;`/,
);
