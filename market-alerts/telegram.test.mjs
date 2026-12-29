import test from "node:test";
import assert from "node:assert/strict";
import { changes } from "./telegram.mjs";
import { ruleVersion, sourceSymbol } from "./rules.ts";
import { sample, start } from "./ui/monitor.ts";
const scan = (end) => {
  const rows = sample(end);
  return { version: ruleVersion, end, rows, universe: rows.map(sourceSymbol) };
};
test("only new confirmed, recent groups go to the channel", () => {
  const initial = scan(start),
    next = scan(start + 1);
  assert.deepEqual(changes(initial, initial).items, []);
  const { items } = changes(initial, next);
  assert.equal(items.filter((i) => i.line.includes("Gold and silver jump together")).length, 1);
  assert.ok(items.every((i) => i.t === next.end));
  assert.deepEqual(changes(next, next).items, []);
  const update = changes(next, scan(start + 2));
  assert.ok(update.items.every((i) => !items.some((prev) => prev.key === i.key)));
  const late = { ...next, end: next.end + 4 };
  assert.deepEqual(changes(initial, late).items, []);
});
test("a new or returning market cannot replay old signals", () => {
  const first = scan(start);
  first.rows = [];
  assert.deepEqual(changes(first, scan(start + 1)).items, []);
});
