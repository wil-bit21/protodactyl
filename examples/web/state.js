(function () {
  var params = new URLSearchParams(window.location.search);
  var state = params.get("protodactyl-state") || "default";
  document.documentElement.setAttribute("data-state", state);

  var helper = document.querySelector('[data-mock-id="email.helper"]');
  var submit = document.querySelector('[data-mock-id="submit"]');
  var email = document.querySelector('[data-mock-id="email.input"]');

  if (state === "error" && helper) {
    helper.textContent = "Enter a valid email";
    if (email) {
      email.setAttribute("aria-invalid", "true");
    }
  }

  if (state === "loading" && submit) {
    submit.setAttribute("data-loading", "true");
    submit.setAttribute("aria-busy", "true");
  }

  if (submit) {
    submit.addEventListener("click", function () {
      window.location.href = "home.html";
    });
  }
})();
