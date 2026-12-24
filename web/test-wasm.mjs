// Checks the WebAssembly build against the native one, using Node:
//   node web/test-wasm.mjs <pathwaysketch.wasm> <examples folder>
// Every example must draw to exactly the same SVG as examples/NAME.svg (made by
// the native program), and export, import and error reporting must work.
import { readFileSync, readdirSync } from "node:fs";
import { join } from "node:path";

const [wasmPath, examples] = process.argv.slice(2);
const { instance } = await WebAssembly.instantiate(readFileSync(wasmPath));
const w = instance.exports;
const enc = new TextEncoder(), dec = new TextDecoder();

function call(fn, ...strings) {
  const args = [];
  const held = [];
  for (const s of strings) {
    const bytes = enc.encode(s);
    const p = w.ps_alloc(bytes.length);
    new Uint8Array(w.memory.buffer, p, bytes.length).set(bytes);
    args.push(p, bytes.length);
    held.push([p, bytes.length]);
  }
  const status = w[fn](...args);
  const out = new Uint8Array(w.memory.buffer, w.ps_result_ptr(), w.ps_result_len()).slice();
  for (const [p, n] of held) w.ps_free(p, n);
  return { ok: status === 0, bytes: out, text: dec.decode(out) };
}

let failures = 0;
const check = (cond, what) => { if (!cond) { failures++; console.log("FAIL:", what); } };

// Every example draws exactly as the native program draws it.
for (const f of readdirSync(examples).filter(f => f.endsWith(".pds"))) {
  const src = readFileSync(join(examples, f), "utf8");
  const r = JSON.parse(call("ps_render", src).text);
  const native = readFileSync(join(examples, f.replace(/\.pds$/, ".svg")), "utf8");
  check(r.errors.length === 0, `${f} has errors`);
  check(r.svg === native, `${f}: the web SVG differs from the native one`);
  console.log(`${r.svg === native ? "same " : "DIFF "} ${f}`);
}

const src = "pathway T\n  R1: A => B [ATP => ADP]\n  R2: B -> C\nend\n";
check(call("ps_export", "tikz", src).text.includes("\\begin{tikzpicture}"), "TikZ export");
check(call("ps_export", "tex", src).text.startsWith("\\documentclass"), "TikZ document export");
check(call("ps_export", "ant", src).text.includes("R1: A + ATP => B + ADP;"), "Antimony export");
check(call("ps_export", "svg", src).text.startsWith("<svg"), "SVG export");
const pdf = call("ps_export", "pdf", src);
check(!pdf.ok && pdf.text.includes("PDF needs LaTeX"), "PDF says it needs LaTeX");
const bad = JSON.parse(call("ps_render", "pathway T\n  R1: A => B [X -> Y]\nend\n").text);
check(bad.svg === null && bad.errors[0].line === 2, "errors are reported with their line");
const imp = call("ps_import", "m.ant", "model m\n J: A + ATP => B + ADP; k*A;\nend\n");
check(imp.ok && imp.text.includes("J: A => B [ATP => ADP]; k*A"), "Antimony import");
check(!call("ps_import", "m.ant", "model m\n x = 1;\nend\n").ok, "import without reactions fails");
check(JSON.parse(call("ps_examples").text).length >= 12, "examples");
check(call("ps_starter").text.startsWith("pathway"), "starter");
// Unicode survives the round trip through memory.
const uni = JSON.parse(call("ps_render", "pathway T\n  R1: A => B\n  A is \"\u03b1-ketoglutarate\"\nend\n").text);
check(uni.svg && uni.svg.includes("\u03b1-ketoglutarate"), "Unicode labels");

console.log(failures === 0 ? "ALL PASSED" : `${failures} FAILED`);
process.exit(failures === 0 ? 0 : 1);
