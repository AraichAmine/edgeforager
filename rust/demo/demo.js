"use strict";

const get = id => document.getElementById(id);
const { alerts, replay } = JSON.parse(document.body.dataset.examples);

function choices(group, change) {
  const buttons = [...document.querySelectorAll(group + " button")];
  function select(index) {
    buttons.forEach((button, i) => button.setAttribute("aria-pressed", i === index));
    change(index, buttons);
  }
  buttons.forEach((button, i) => button.addEventListener("click", () => select(i)));
  select(0);
  return select;
}

function badge(id, passed, label) {
  get(id).className = "tag " + (passed ? "good" : "neutral");
  get(id).textContent = label;
}

choices("#rates .choices", index => {
  const row = alerts[index];
  get("price").textContent = row.cents + "¢";
  get("percent").textContent = "+" + ((row.cents - 40) / 40 * 100).toFixed(1) + "%";
  badge("verdict", row.alert, row.alert ? "Would alert" : "No alert");
  get("reason").textContent = row.alert
    ? "The move exceeds 15%. Both sides clear $100, with $240 on YES and $" + row.no + " on NO."
    : row.move
      ? "Only $" + row.no + " is available on NO. The price move qualifies, but the $100 liquidity check fails."
      : "Exactly 15% stays quiet. The move must exceed 15% before EdgeForager checks liquidity.";
});

replay.forEach((row, i) => {
  const button = document.createElement("button");
  button.textContent = i === 0 ? "Start" : i === 1 ? "Next block" : "+" + row.seconds + "s";
  document.querySelector("#replay .choices").append(button);
});
choices("#replay .choices", index => {
  const row = replay[index];
  const positive = row.net > 0;
  badge("result", positive, positive ? "Covers costs" : "Below costs");
  get("net").className = positive ? "good" : "error";
  get("net").textContent = (positive ? "+" : "") + row.net.toFixed(6);
  get("block").textContent = row.block.toLocaleString("en-US");
  get("calculation").textContent = "The spread before network costs was " + row.gross.toFixed(6)
    + " USDC. Estimated costs were " + row.gas.toFixed(6) + " USDC.";
});

const show = choices(".cases", (index, buttons) => {
  buttons.forEach((button, i) => get(button.getAttribute("aria-controls")).hidden = i !== index);
  get("position").textContent = "Example " + (index + 1) + " of " + buttons.length;
  get("next").textContent = index + 1 === buttons.length ? "Back to alerts ↑" : "Next example →";
  get("next").onclick = () => {
    const next = (index + 1) % buttons.length;
    show(next);
    buttons[next].focus();
  };
});
