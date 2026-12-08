# @dprint/rustfmt

npm distribution of [dprint-plugin-rustfmt](https://github.com/dprint/dprint-plugin-rustfmt) which is an adapter plugin for [rustfmt](https://github.com/rust-lang/rustfmt).

Use this with [@dprint/formatter](https://github.com/dprint/js-formatter) or just use @dprint/formatter and download the [dprint-plugin-rustfmt Wasm file](https://github.com/dprint/dprint-plugin-rustfmt/releases).

## Example

```ts
import { createFromBuffer } from "@dprint/formatter";
import { getBuffer } from "@dprint/rustfmt";

const formatter = createFromBuffer(getBuffer());

console.log(formatter.formatText({
  filePath: "main.rs",
  fileText: "fn main(){println!(\"hello\");}",
}));
```
