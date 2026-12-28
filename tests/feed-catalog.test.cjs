const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const vm = require("node:vm");

function element() {
  return {
    children: [], value: "", dataset: {},
    append(...nodes) { this.children.push(...nodes); },
    replaceChildren() { this.children = []; },
    get childElementCount() { return this.children.length; },
    setAttribute() {}, contains() { return false; }, querySelectorAll() { return []; }
  };
}

test("Selected finds either configured symbol on one provider without searching private fields", async () => {
  const context = {
    document: { createElement: element, createElementNS: element },
    window: { addEventListener() {} }, structuredClone
  };
  const filename = require.resolve("../rust/web/feed-catalog.js");
  vm.runInNewContext(fs.readFileSync(filename, "utf8"), context, { filename });
  const nodes = {};
  const $ = id => nodes[id] ??= element();
  const actions = [{ id: "get_history", signature: "(symbol='SPY', period='3mo')" }];
  const request = async () => ({ providers: [
    { id: "yahoo", name: "Yahoo Finance", category: "Stocks, options and filings", actions },
    { id: "other", name: "Other", category: "Stocks, options and filings", actions }
  ] });
  const catalog = context.feedCatalog({ $, request, preset: { checked: false } });
  await new Promise(resolve => setImmediate(resolve));
  const saved = ["AAPL", "MSFT"].map(symbol => ({
    provider: "yahoo", action: "get_history", params: { symbol, period: "3mo" }, instructions: "private-example"
  }));
  catalog.load([...saved, { provider: "other", action: "get_history", params: { symbol: "TSLA" } }]);
  const [bar, , , cards] = $("gallery").children;
  const [tabs, search] = bar.children;
  tabs.children.find(b => b.value === "Selected").onclick();
  function results(query) {
    search.value = query;
    search.oninput();
    return cards.children.map(b => b.value);
  }
  assert.deepEqual(results("AAPL"), ["yahoo"]);
  assert.deepEqual(results("  aapl "), ["yahoo"]);
  assert.deepEqual(results("msft"), ["yahoo"]);
  assert.deepEqual(results("NVDA"), []);
  assert.deepEqual(results("private-example"), []);
  assert.deepEqual(results(""), ["yahoo", "other"]);
  assert.equal($("chosen-feeds").childElementCount, 3);
});
