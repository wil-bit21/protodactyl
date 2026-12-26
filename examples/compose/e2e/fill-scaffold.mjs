import { readFileSync, writeFileSync } from "node:fs";

const [file, composable] = process.argv.slice(2);
const text = readFileSync(file, "utf8");
if (!text.includes('"default" to { },')) {
  console.error(`${file} has no empty default state to fill`);
  process.exit(1);
}
const filled = text
  .replace('"default" to { },', `"default" to { ${composable}() },`)
  .replace("import androidx.test.ext", `import dev.protodactyl.example.${composable}\nimport androidx.test.ext`);
writeFileSync(file, filled);
