const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const vm = require("node:vm");

function element() {
  return {
    children: [], value: "", dataset: {},
    append(...nodes) { this.children.push(...nodes); },
    replaceChildren() { this.children = []; },
    showModal() { this.open = true; }, close() { this.open = false; }, focus() {},
    querySelector(selector) {
      return this.children.map(label => label.children[0]).find(input => selector === '[name="' + input.name + '"]');
    },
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

test("reselecting an action or refreshing access keeps the editor's inputs", async () => {
  let refresh, missing = [];
  const context = {
    document: { createElement: element, createElementNS: element },
    window: { addEventListener(type, cb) { if (type === "focus") refresh = cb; } },
    structuredClone
  };
  const filename = require.resolve("../rust/web/feed-catalog.js");
  vm.runInNewContext(fs.readFileSync(filename, "utf8"), context, { filename });
  const nodes = {};
  const $ = id => nodes[id] ??= element();
  const request = async () => ({ limit: 34, providers: [
    { id: "yahoo", name: "Yahoo Finance", category: "Stocks, options and filings", actions: [
      { id: "get_history", signature: "(symbol='SPY', period='3mo')", missing, requires: ["yahoo"],
        params: [{name: "symbol"}, {name: "period", choices: ["3mo", "6mo"]}] },
      { id: "yahoo_signal", signature: "(symbol='SPY')", missing, requires: ["yahoo"], params: [{name: "symbol"}] }
    ] }
  ] });
  const catalog = context.feedCatalog({ $, request, preset: { checked: false }, changed() {} });
  await refresh();
  catalog.load([{ provider: "yahoo", action: "get_history", params: { symbol: "AAPL", period: "3mo" } }]);
  $("chosen-feeds").children[0].onclick();
  const [options, fields] = $("feed-fields").children.slice(-3);
  const input = index => fields.children[index].children[0];
  input(0).value = "MSFT";
  input(1).value = "6mo";
  options.children[0].onclick();
  assert.equal(input(0).value, "MSFT");
  assert.equal(input(1).value, "6mo");
  missing = ["yahoo"];
  await refresh();
  assert.equal($("feed-add").disabled, true);
  missing = [];
  await refresh();
  assert.equal($("feed-add").disabled, false);
  assert.equal(input(0).value, "MSFT");
  assert.equal(input(1).value, "6mo");
  const submit = () => $("feed-editor").onsubmit({preventDefault() {}});
  input(1).value = "banana";
  submit();
  assert.match($("feed-error").textContent, /3mo, 6mo/);
  assert.equal(catalog.actions()[0].params.symbol, "AAPL");
  input(1).value = "6mo";
  submit();
  assert.equal(catalog.actions()[0].params.symbol, "MSFT");
  assert.equal(catalog.actions()[0].params.period, "6mo");
  $("chosen-feeds").children[0].onclick();
  $("feed-fields").children.at(-3).children[1].onclick();
  assert.equal($("feed-fields").children.at(-2).children.length, 1);
});
