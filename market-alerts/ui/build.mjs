import { build } from "esbuild";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
process.chdir(fileURLToPath(new URL(".", import.meta.url)));
const out = "../../rust/demo/";
const licenses = ["react", "react-dom", "scheduler", "lucide-react"]
  .map((p) => readFileSync("node_modules/" + p + "/LICENSE", "utf8"))
  .join("\n");
await build({
  entryPoints: ["main.tsx"],
  bundle: true,
  minify: true,
  jsx: "automatic",
  target: "es2022",
  external: ["/*.woff2"],
  define: { "process.env.NODE_ENV": '"production"' },
  banner: { js: "/*!\n" + licenses.replace(/[ \t]+$/gm, "") + "\n*/" },
  outfile: out + "market.js",
});
await build({
  entryPoints: ["../run.mjs"],
  bundle: true,
  platform: "node",
  banner: {
    js: `if(Number(process.versions.node.split(".")[0])<24)throw Error("Live scans need Node 24 or newer.");
const parent=process.ppid;
setInterval(()=>{if(process.ppid!==parent)process.exit(0)},1000).unref();`,
  },
  format: "esm",
  target: "node24",
  minify: true,
  outfile: out + "scanner.mjs",
});
