const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const vm = require("node:vm");
const context = {};
const filename = require.resolve("../rust/web/swarm.js");
vm.runInNewContext(fs.readFileSync(filename, "utf8"), context, { filename });
const { studyRows, swarmGroups } = context;
const turn = { kind: "study", agents: 3, rounds: 2, completed: 0, phase: "turn" };
const working = group => group.rows.filter(r => r.state === "Working").map(r => r.name).join(", ");

test("a round starts fresh, and only one lead or reviewer has the turn", () => {
  const setup = studyRows({ ...turn, phase: "preparing" });
  assert.equal(working(setup), "Study setup");
  for (let completed = 0; completed < 6; completed++) {
    const group = studyRows({ ...turn, completed });
    assert.equal(working(group), "Agent " + (completed % 3 + 1));
    assert.equal(group.rows.filter(r => r.state === "Done").length, completed % 3);
    assert.equal(group.rows.at(-1).state, "Waiting");
  }
  const review = studyRows({ ...turn, completed: 6, phase: "review" });
  assert.equal(working(review), "Reviewer");
  assert.equal(review.progress, "Round 2 of 2 · 3 of 3 done");
  assert.equal(working(studyRows({ ...turn, completed: 6, phase: "saving" })), "Saving report");
});

test("a helper belongs to its current lead and does not double the running task count", () => {
  const group = studyRows({ ...turn, helper: 1, completed: 4 });
  assert.equal(working(group), "Helper 1");
  assert.equal(group.rows[1].state, "Waiting");
  assert.equal(group.rows[2].detail, "For Agent 2");
});

test("keep simultaneous public work, mandate checks, validation and study separate", () => {
  const jobs = [
    turn, { kind: "collect", task: "depth" }, { kind: "collect", task: "burst" },
    { kind: "scan", phase: "verifier", mandate: "a" }, { kind: "scan", phase: "prices", mandate: "b" },
  ];
  const groups = swarmGroups({
    jobs, collectors: 2, study: true, scans: 2, research: { validating: true },
  }, [{ id: "b", name: "Prices" }]);
  assert.equal(working(groups.collect), "Order books, Base follow-up");
  assert.equal(working(groups.scan), "Verifier, Price monitor, Historical test");
  assert.equal(groups.scan.rows[0].detail, undefined);
  assert.equal(groups.scan.rows[1].detail, "Prices");
  assert.equal(working(groups.study), "Agent 1");
});

test("an idle watcher is not active and legacy markers do not invent agents", () => {
  const research = { watching: true, scheduled: true };
  const idle = swarmGroups({ research }, []);
  assert.ok(Object.values(idle).every(group => !group.rows.length));
  const legacy = swarmGroups({ research, study: true, scans: 1, collecting: true }, []);
  assert.equal(working(legacy.study), "Study");
  assert.equal(working(legacy.scan), "Market scan");
  assert.equal(working(legacy.collect), "Public data");
  assert.equal(working(studyRows({ ...turn, agents: 100000 })), "Study");
});

test("the dashboard header follows the active role and preserves a pending pause", () => {
  vm.runInNewContext(fs.readFileSync(require.resolve("../rust/web/research-status.js"), "utf8"), context);
  const a = { study: true, jobs: [{ ...turn, completed: 2 }], research: { mode: "enabled" } };
  const groups = swarmGroups(a, []);
  assert.equal(context.researchStatus(a, groups)[2], "Agent 3");
  a.research.mode = "paused";
  assert.equal(context.researchStatus(a, groups)[1], "Pausing");
});

test("inconsistent activity records keep the study live without inventing a turn", () => {
  for (const invalid of [
    { phase: "preparing", completed: 1 },
    { phase: "turn", completed: 6 },
    { phase: "review", completed: 5 },
    { phase: "saving", completed: 4 },
    { phase: "unknown" },
  ]) {
    const group = studyRows({ ...turn, ...invalid });
    assert.equal(working(group), "Study");
    assert.equal(group.progress, undefined);
  }
});

test("mandate planning runs separately from the analyst and scorer", () => {
  const activity = { scans: 1, research: {}, jobs: [{kind:"scan", phase:"planning", mandate:"a"}] };
  const group = swarmGroups(activity, [{id:"a", name:"Stock checks"}]).scan;
  assert.equal(working(group), "Verification planner");
  assert.equal(group.rows[0].detail, "Stock checks");
});
