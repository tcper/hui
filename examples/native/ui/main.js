const $ = (id) => document.getElementById(id);

const system = await hui.invoke("system");
for (const [key, value] of Object.entries(system)) {
  $("system").insertAdjacentHTML("beforeend", `<dt>${key}</dt><dd></dd>`);
  $("system").lastElementChild.textContent = value;
}

try {
  for (const name of await hui.invoke("list", system.dir)) {
    const li = document.createElement("li");
    li.textContent = name;
    $("files").append(li);
  }
} catch (e) {
  $("files").innerHTML = `<li class="error"></li>`;
  $("files").firstChild.textContent = e.message;
}

hui.on("progress", ([done, of]) => {
  $("fill").style.width = `${(done / of) * 100}%`;
  $("status").textContent = `${done} of ${of}`;
});

$("start").addEventListener("click", async () => {
  $("start").disabled = true;
  $("status").textContent = await hui.invoke("work", 20);
  $("start").disabled = false;
});
