const form = document.getElementById("login");
const errors = document.getElementById("errors");
const result = document.getElementById("result");

form.addEventListener("invalid", (e) => {
  errors.textContent = `${e.target.name} is required`;
}, true);

form.addEventListener("submit", (e) => {
  e.preventDefault();
  const data = Object.fromEntries(new FormData(form));
  if (data.password.length < 8) {
    errors.textContent = "Password must be at least 8 characters";
    return;
  }
  errors.textContent = "";
  result.textContent = JSON.stringify(data, null, 2);
});

form.addEventListener("reset", () => {
  errors.textContent = "";
  result.textContent = "Not submitted yet.";
});

document.getElementById("role").addEventListener("change", (e) => {
  console.log("role:", e.target.value);
});
