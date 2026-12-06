// First use, after the recovery key: a Blankey Online account by a code sent to an email, which brings the AI
// assistant, or, for a user who skips it, how an AI assistant on this computer connects. It ends on the Cases page,
// which points at the sample case.

import { useEffect, useRef, useState } from "../vendor/preact-htm.js";
import { call, invoke, refreshRelay } from "./api.js";
import { enterApp, LanguagePick } from "./gate.js";
import { t } from "./i18n.js";
import { html, Icon, useStore } from "./lib.js";
import { stateLabel } from "./pages/settings.js";
import { dialog, toast } from "./ui/feedback.js";

const ONLINE = [
  ["magic", () => t("An AI assistant inside every case")],
  ["person", () => t("ID cards and other known documents read straight into profiles")],
  ["links", () => t("Links that collect details and files from your clients")],
  ["connections", () => t("Web assistants such as claude.ai reach Blankey on this computer")],
];

// what a workspace without an account goes without, in the Skip dialog
const LOST = [
  () => t("your cases have no AI assistant"),
  () => t("ID cards are not read into profiles"),
  () => t("there are no links that collect details and files from your clients"),
  () => t("claude.ai and ChatGPT cannot reach Blankey"),
];

// the relay states of a workspace with an account
const SIGNED_IN = ["connecting", "connected", "offline", "account_needs_attention"];

/** Leaves the wizard for the Cases page, where New case makes the sample case. */
async function finish() {
  await call("first_use_set", { stage: "case" });
  await enterApp();
}

export function Welcome() {
  const [page, setPage] = useState("online");
  useEffect(() => {
    refreshRelay().catch(() => {});
  }, []);
  return html`
    <div class="gate welcome" data-tauri-drag-region>
      <${LanguagePick} />
      <div class="gate-card wide">
        <img src="icon.png" alt="" class="gate-icon" />
        ${page === "online" ? html`<${Account} onSkip=${() => setPage("agent")} />` : html`<${Agent} onBack=${() => setPage("online")} />`}
      </div>
    </div>`;
}

/** The Blankey Online account: an email, then the code sent to it; or the account this workspace already has. */
function Account({ onSkip }) {
  const { relay } = useStore();
  const [step, setStep] = useState("email");
  const [email, setEmail] = useState("");
  // the address the last code went to
  const [sent, setSent] = useState("");
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const form = useRef();
  useEffect(() => form.current?.querySelector("input")?.focus(), [step]);

  if (SIGNED_IN.includes(relay?.state)) return html`<${SignedIn} relay=${relay} />`;

  /** Runs backend calls with the buttons disabled; a message they throw shows under the form. */
  const run = async (action) => {
    setError("");
    setBusy(true);
    try {
      await action();
    } catch (err) {
      // the backend's messages are English; the catalog has them
      setError(t(String(err)));
    } finally {
      setBusy(false);
    }
  };
  // the form's own values: a submit can come before the render of the last keystroke
  const field = (e, name) => String(new FormData(e.currentTarget).get(name) ?? "").trim();
  const send = (e) => {
    e.preventDefault();
    const address = field(e, "email");
    run(async () => {
      try {
        await invoke("relay_email_start", { email: address });
      } catch (err) {
        // the relay refuses another code to the same address within a minute; the one already sent still works
        if (address && address === sent) {
          setEmail(address);
          setStep("code");
        }
        throw err;
      }
      setEmail(address);
      setSent(address);
      setStep("code");
    });
  };
  const verify = (e) => {
    e.preventDefault();
    const code = field(e, "code");
    run(async () => {
      await invoke("relay_email_verify", { email, code });
      await refreshRelay();
    });
  };
  const resend = () =>
    run(async () => {
      await invoke("relay_email_start", { email });
      toast(t("A new code is on its way."));
    });
  const back = () => {
    setError("");
    setStep("email");
  };

  if (step === "code") {
    // after the right code the app signs in, then connects; signed out again, the step is usable once more
    const waiting = busy || relay?.state === "signing_in";
    return html`
      <h1>${t("Check your email")}</h1>
      <p class="muted">${t("We sent a 6-digit code to {email}.", { email })}</p>
      <form class="welcome-form" key="code" ref=${form} noValidate onSubmit=${verify}>
        <input id="welcome-code" name="code" class="mono" inputmode="numeric" autocomplete="one-time-code" maxlength="7"
          aria-label=${t("Code")} />
        <button class="primary" disabled=${waiting}>${t("Continue")}</button>
      </form>
      <p class="error">${error}</p>
      <p class="welcome-links small">
        <button type="button" class="link" disabled=${waiting} onClick=${resend}>${t("Send a new code")}</button>
        <button type="button" class="link" disabled=${waiting} onClick=${back}>${t("Use another email")}</button>
      </p>
      <${Skip} onSkip=${onSkip} />`;
  }
  return html`
    <h1>${t("Register for Blankey Online")}</h1>
    <p class="muted">${t("Your data stays encrypted on this computer. A Blankey Online account adds:")}</p>
    <${Points} />
    <form class="welcome-form" key="email" ref=${form} noValidate onSubmit=${send}>
      <input id="welcome-email" name="email" type="email" autocomplete="email" spellcheck="false" placeholder=${t("Email address")}
        value=${email} onInput=${(e) => setEmail(e.target.value)} />
      <button class="primary" disabled=${busy}>${t("Send code")}</button>
    </form>
    <p class="error">${error}</p>
    <${Terms} />
    <${Skip} onSkip=${onSkip} />`;
}

/** What a Blankey Online account adds, as the wizard's list. */
const Points = () => html`
  <ul class="welcome-points">
    ${ONLINE.map(([icon, text]) => html`<li><${Icon} name=${icon} /> ${text()}</li>`)}
  </ul>`;

/** The line on the terms, with the names of the two pages as links that open them in the browser. */
function Terms() {
  const names = { terms: t("Terms of Service"), privacy: t("Privacy Policy") };
  const parts = t("By continuing you agree to the {terms} and the {privacy}.").split(/\{(terms|privacy)\}/);
  return html`
    <p class="welcome-terms small muted">
      ${parts.map((part, i) =>
        i % 2 ? html`<button type="button" class="link" onClick=${() => call("relay_open_terms", { page: part }).catch(() => {})}>${names[part]}</button>` : part
      )}
    </p>`;
}

/** The way past the account, in the corner; a dialog first says what a workspace without one goes without. */
function Skip({ onSkip }) {
  const skip = async () => {
    const text = [
      t("Without an account:"),
      ...LOST.map((line) => `• ${line()}`),
      "",
      t("Your data stays encrypted on this computer either way. You can sign in later in Settings."),
    ].join("\n");
    const answer = await dialog({ title: t("Continue without an account?"), text, ok: t("Continue anyway"), cancel: t("Create the account") });
    if (answer) onSkip();
  };
  return html`<button type="button" class="link muted small welcome-skip" onClick=${skip}>${t("Skip")}</button>`;
}

/** The account this workspace is signed in with, and the way on to Cases once it is connected. */
function SignedIn({ relay }) {
  const { state } = relay;
  return html`
    <h1>${t("Blankey is better online")}</h1>
    <p class="muted">${t("Your data stays encrypted on this computer. A Blankey Online account adds:")}</p>
    <${Points} />
    <div class="welcome-actions">
      <p class="welcome-account">
        <span class=${`dot ${state === "connected" ? "up" : "down"}`}></span>
        ${state === "connected" ? relay.account : stateLabel(state)}
      </p>
      ${relay.chat && html`<p class="muted" id="welcome-chat">${t("The AI assistant is on.")}</p>`}
      <button class="primary" disabled=${state === "connecting"} onClick=${finish}>${t("Continue")}</button>
    </div>`;
}

function Agent({ onBack }) {
  const { status } = useStore();
  // ChatGPT reaches only addresses on the internet, which Blankey has through Blankey Online
  const [chatgpt, setChatgpt] = useState(false);
  const claude = async () => {
    const name = await call("connect_claude_desktop");
    toast(t("Blankey was added to {name}. Restart Claude Desktop to see it.", { name }), 5000);
  };
  const copy = async () => {
    await call("copy_text", { text: status.mcp_url });
    toast(t("Address copied."));
  };
  return html`
    <h1>${t("Connect an AI assistant")}</h1>
    <p class="muted">${t("Without Blankey Online, an assistant on this computer works with Blankey through MCP. Connect yours:")}</p>
    <div class="welcome-agents">
      <button onClick=${claude}>Claude Desktop</button>
      <button onClick=${() => setChatgpt(true)}>ChatGPT</button>
    </div>
    ${chatgpt &&
    html`<p class="muted" id="welcome-chatgpt">
      ${t("ChatGPT connects only to addresses on the internet. Sign in to Blankey Online, then add its connector URL from Settings in ChatGPT.")}${" "}
      <button class="link" onClick=${onBack}>${t("Sign in to Blankey Online")}</button>
    </p>`}
    <p class="welcome-address">
      <span class="muted">${t("Any other assistant:")}</span>
      <span class="mono selectable" id="welcome-mcp">${status.mcp_url}</span>
      <button class="link" onClick=${copy}>${t("Copy")}</button>
    </p>
    <div class="welcome-actions">
      <button class="primary" onClick=${finish}>${t("Continue")}</button>
      <button class="link" onClick=${onBack}>${t("Back")}</button>
    </div>`;
}
