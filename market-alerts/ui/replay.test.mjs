import assert from "node:assert/strict";
import test from "node:test";
import { facts } from "../explain.mjs";
import { start, lastStep, sample, evaluate } from "./monitor.ts";
import recording from "./notes.json" with { type: "json" };

test("recorded explanations match all verified groups throughout the replay", () => {
  const used = new Set();
  for (let t = start; t <= lastStep; t++) {
    const rows = sample(t);
    assert.equal(rows.length, 22);
    const { alerts } = evaluate(rows, t);
    assert.ok(alerts.length >= 4);
    for (const card of alerts) {
      const note = recording.notes[card.key];
      assert.ok(note?.text, card.key);
      assert.deepEqual(note.evidence, facts(card, rows), card.key);
      used.add(card.key);
    }
  }
  assert.deepEqual(used, new Set(Object.keys(recording.notes)));
});
test("first scan connects gold and silver with their volume and overlapping price evidence", () => {
  const { alerts } = evaluate(sample(start + 1), start + 1);
  const first = alerts[0];
  assert.equal(first.id, "GC");
  assert.equal(first.pair, "SI");
  assert.ok(first.windows.some((w) => w.volume));
  assert.deepEqual(
    first.windows.map((w) => w.minutes ?? 5).sort((a, b) => a - b),
    [5, 15, 60],
  );
});
