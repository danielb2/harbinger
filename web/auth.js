// Auth page behavior: fetch the current first-run state and submit the visible
// form with fetch to the existing /auth/setup or /auth/login endpoint. The
// static document already has a working login form for a no-JS client; this
// module switches to the setup form on a fresh instance and reports failures
// inline instead of navigating away from the page.
const loginForm = document.getElementById("auth-login-form");
const setupForm = document.getElementById("auth-setup-form");
const status = document.getElementById("auth-status");

// Once the user has typed or submitted, the /auth/state fetch must not swap
// the form underneath them: it picks which form a fresh page shows, nothing
// more. Typing (not mere focus) is the guard, so a first-run visitor who has
// not typed anything still gets the setup form when the state lands.
let userEngaged = false;
for (const form of [loginForm, setupForm]) {
  form?.addEventListener("input", () => {
    userEngaged = true;
  });
  form?.addEventListener("submit", () => {
    userEngaged = true;
  });
}

const show = (form, other) => {
  if (!form || !other) return;
  form.hidden = false;
  other.hidden = true;
};

const bindSubmit = (form) => {
  form?.addEventListener("submit", async (event) => {
    event.preventDefault();
    status.textContent = "";
    const submit = form.querySelector("button[type='submit']");
    if (submit) submit.disabled = true;
    try {
      const body = new URLSearchParams(new FormData(form));
      const response = await fetch(form.action, {
        method: "POST",
        body,
        credentials: "same-origin",
        redirect: "follow",
      });
      if (response.ok) {
        // The auth endpoints redirect to "/" on success with the session cookie.
        window.location.assign("/");
        return;
      }
      const message = (await response.text()).trim();
      if (response.status === 401) status.textContent = "Incorrect password. Try again.";
      else if (response.status === 409) status.textContent = "Administrator setup has already completed. Sign in instead.";
      else if (response.status === 400) status.textContent = message || "Passwords do not match or the password is too short.";
      else status.textContent = message || `Sign in failed (${response.status}).`;
    } catch (_) {
      status.textContent = "Could not reach Harbinger. Check that the server is running.";
    } finally {
      if (submit) submit.disabled = false;
    }
  });
};

const loadState = async () => {
  if (userEngaged) return;
  try {
    const response = await fetch("/auth/state", { cache: "no-store", credentials: "same-origin" });
    if (!response.ok) return;
    const payload = await response.json();
    if (payload.setup === true) {
      document.title = "Create administrator login · harbinger";
      show(setupForm, loginForm);
    } else {
      document.title = "Sign in · harbinger";
      show(loginForm, setupForm);
    }
  } catch (_) {
    // Keep the static login form; a submit reports the connection failure.
  }
};

bindSubmit(loginForm);
bindSubmit(setupForm);
loadState();
