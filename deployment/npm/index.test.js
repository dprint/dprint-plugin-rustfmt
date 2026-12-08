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

// only the items the range touches are formatted
const rangeText = "fn a(){let x=1;}\nfn b(){let y=2;}\n";
const rangeStart = Buffer.byteLength(rangeText.slice(0, rangeText.indexOf("fn b")));
const rangeResult = formatter.formatText({
  filePath: "main.rs",
  fileText: rangeText,
  bytesRange: [rangeStart, Buffer.byteLength(rangeText)],
});
assert.strictEqual(rangeResult, "fn a(){let x=1;}\nfn b() {\n    let y = 2;\n}\n");
