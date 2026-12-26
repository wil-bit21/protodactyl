import { readFileSync, writeFileSync } from "node:fs";

const [file, widget, ...imports] = process.argv.slice(2);
const text = readFileSync(file, "utf8");
if (!text.includes("const Placeholder()")) {
  console.error(`${file} has no Placeholder to replace`);
  process.exit(1);
}
const lines = imports.map((name) => `import '${name}';`).join("\n");
const filled = text
  .replace("import 'package:flutter/widgets.dart';\n", "")
  .replaceAll("const Placeholder()", `buildApp(const ${widget}())`)
  .replace("void main()", `${lines}\n\nvoid main()`);
writeFileSync(file, filled);
