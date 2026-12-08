let count = 0;
const countEl = document.getElementById("count");

function render() {
  countEl.textContent = count;
}

function reset() {
  count = 0;
  render();
}

document.getElementById("inc").addEventListener("click", () => {
  count++;
  render();
});
