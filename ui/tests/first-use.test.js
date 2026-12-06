import assert from "node:assert/strict";
import { before, test } from "node:test";
import { seed } from "./backend.js";
import { $, $$, action, byText, check, choose, click, settle, startApp, submit, text, type } from "./setup.js";

let backend;
const signedOut = { ...seed().relay, signed_in: false, state: "signed_out", account: null, chat: false };
const relay = async (change) => {
  Object.assign(backend.db.relay, change);
  backend.emit("relay-status");
  await settle();
};
// the relay sends another code to the same address only a minute after the last
const aMinuteLater = () => {
  backend.db.emailSentAt -= 60_000;
};

before(async () => {
  backend = await startApp({ initialized: false, unlocked: false, relay: signedOut, chats: {} });
});

test("the language is picked on the first screen", async () => {
  assert.equal(text(".gate h1"), "Create your vault");
  await choose($("#gate-language"), "bg");
  assert.deepEqual(backend.called("language_set").at(-1), { language: "bg" });
  assert.equal(text(".gate h1"), "Създайте трезора си");
  await choose($("#gate-language"), "en");
  assert.equal(text(".gate h1"), "Create your vault");
});

test("after the recovery key comes the wizard, not the app", async () => {
  const form = $(".gate form");
  await type($("input[name=password]", form), "secret-pw");
  await type($("input[name=confirm]", form), "secret-pw");
  await submit(form);
  assert.ok($("#gate-language"));
  await check($(".gate input[type=checkbox]"));
  await submit($(".gate form"));
  assert.equal(text(".gate h1"), "Register for Blankey Online");
  assert.ok($("#gate-language"));
  assert.ok($(".welcome-skip"));
  assert.equal($(".app"), null);
});

test("an email gets a code; a bad address says so", async () => {
  await type($("#welcome-email"), "you at example");
  await submit($(".welcome-form"));
  assert.equal(text(".gate .error"), "Enter a valid email address.");

  await type($("#welcome-email"), " new@example.com ");
  await submit($(".welcome-form"));
  assert.deepEqual(backend.called("relay_email_start").at(-1), { email: "new@example.com" });
  assert.equal(text(".gate h1"), "Check your email");
  assert.equal(text(".gate-card p.muted"), "We sent a 6-digit code to new@example.com.");
  assert.equal(text(".gate .error"), "");
});

test("the terms and the privacy policy open in the browser", async () => {
  await click(byText(".welcome-links button", "Use another email"));
  assert.equal(text(".welcome-terms"), "By continuing you agree to the Terms of Service and the Privacy Policy.");
  await click(byText(".welcome-terms button", "Terms of Service"));
  await click(byText(".welcome-terms button", "Privacy Policy"));
  assert.deepEqual(backend.called("relay_open_terms"), [{ page: "terms" }, { page: "privacy" }]);
  aMinuteLater();
  await submit($(".welcome-form"));
  assert.equal(text(".gate h1"), "Check your email");
  assert.equal(text(".gate .error"), "");
});

test("a wrong code says so; a new code can be sent a minute after the last, or another email used", async () => {
  await type($("#welcome-code"), "654321");
  await submit($(".welcome-form"));
  assert.deepEqual(backend.called("relay_email_verify").at(-1), { email: "new@example.com", code: "654321" });
  assert.equal(text(".gate .error"), "That code is not right. Check the email and try again.");
  assert.equal($(".welcome-form button.primary").disabled, false);

  await click(byText(".welcome-links button", "Send a new code"));
  assert.equal(text(".gate .error"), "Too many codes were asked for. Wait a minute and try again.");
  aMinuteLater();
  await click(byText(".welcome-links button", "Send a new code"));
  assert.equal(text(".gate .error"), "");
  assert.equal(text("#toast"), "A new code is on its way.");

  await click(byText(".welcome-links button", "Use another email"));
  assert.equal(text(".gate h1"), "Register for Blankey Online");
  assert.equal($("#welcome-email").value, "new@example.com");
  await submit($(".welcome-form"));
  assert.equal(text(".gate h1"), "Check your email", "the code already sent to the address still works");
  assert.equal(text(".gate .error"), "Too many codes were asked for. Wait a minute and try again.");
  assert.equal($("#welcome-code").getAttribute("aria-label"), "Code");
});

test("the right code signs in: the account and its assistant show, Skip goes away", async () => {
  await type($("#welcome-code"), "123 456");
  await submit($(".welcome-form"));
  assert.deepEqual(backend.called("relay_email_verify").at(-1), { email: "new@example.com", code: "123 456" });
  assert.equal(text(".welcome-account"), "Connecting");
  assert.equal(byText(".welcome-actions button", "Continue").disabled, true);
  assert.equal($(".welcome-skip"), null);

  await settle(300);
  assert.equal(text(".welcome-account"), "new@example.com");
  assert.equal(text("#welcome-chat"), "The AI assistant is on.");
  assert.equal(byText(".welcome-actions button", "Continue").disabled, false);
  assert.equal(backend.called("relay_login").length, 0, "no browser");
});

test("the code step waits while the app signs in, and works again when the session ends signed out", async () => {
  await relay({ signed_in: false, state: "signing_in", account: null, chat: false });
  assert.equal(text(".gate h1"), "Check your email");
  assert.equal($(".welcome-form button.primary").disabled, true);
  assert.deepEqual($$(".welcome-links button").map((b) => b.disabled), [true, true]);

  await relay({ state: "signed_out" });
  assert.equal($(".welcome-form button.primary").disabled, false);
  assert.deepEqual($$(".welcome-links button").map((b) => b.disabled), [false, false]);

  aMinuteLater();
  await click(byText(".welcome-links button", "Send a new code"));
  await type($("#welcome-code"), "123456");
  await submit($(".welcome-form"));
  await settle(300);
  assert.equal(text(".welcome-account"), "new@example.com");
});

test("Continue lands on Cases, which offers the sample case and a start from the user's own document", async () => {
  await click(byText(".welcome-actions button", "Continue"));
  assert.deepEqual(backend.called("first_use_set").at(-1), { stage: "case" });
  assert.ok($(".app"));
  assert.equal(text(".start-label"), "Welcome to Blankey");
  assert.equal(text(".start h1"), "Fill legal documents in minutes.");
  assert.deepEqual($$(".start-card h2").map((el) => el.textContent), ["Try the sample case", "Start with my own document"]);
  assert.equal(text(".start-card p"), "An invented loan contract and two invented people. About 2 minutes.");
  assert.deepEqual($$("button.coach").map((b) => b.textContent), ["Open the sample case"]);
  assert.equal($(".modal"), null, "nothing pops up");
});

test("the sample case opens on the chat, with a guide that asks the assistant itself", async () => {
  await click(byText(".start button", "Open the sample case"));
  assert.deepEqual(backend.called("create_sample_case").at(-1), { sample: "loan" });
  assert.equal(text(".case-item.active .title"), "Sample: loan contract");
  assert.equal(text(".case-tabs .chip.active"), "AI assistant");
  assert.deepEqual($$(".guide-steps li").map((li) => li.textContent.trim()), ["1Ask for a template", "2Ask to fill it in", "3Check and generate"]);
  assert.equal(text(".guide-steps li.current"), "1Ask for a template");
  assert.equal(text(".guide-text h3"), "Ask the assistant for a template");
  assert.equal($(".offer"), null);
  assert.equal($$("button.coach").length, 0);
  assert.deepEqual($$(".chat-starters .chip").map((c) => c.textContent), [
    "Make a template from the sample contract in this case",
    "Fill in the contract for the lender and the borrower",
  ]);
  assert.deepEqual($$(".guide-actions button").map((b) => b.textContent), ["Ask the assistant", "Copy"]);
  await click(byText(".guide-actions button", "Ask the assistant"));
  assert.deepEqual(backend.called("send_chat_message").at(-1), { caseId: 1, text: "Make a template from the sample contract in this case" });
  await click(byText(".guide-actions button", "Copy"));
  assert.equal(backend.called("copy_text").at(-1).text, "Make a template from the sample contract in this case");
});

test("without the case chat, the guide's prompt is for an assistant of the user's own", async () => {
  backend.db.relay.chat = false;
  backend.emit("relay-status");
  await click(document.body);
  assert.deepEqual($$(".guide-actions button").map((b) => b.textContent), ["Copy"]);
  await click(byText(".guide-actions button", "Copy"));
  assert.equal(backend.called("copy_text").at(-1).text, "In Blankey, open the case “Sample: loan contract”. Make a template from the sample contract in this case");
  assert.equal(text(".offer h3"), "Try the built-in assistant");
});

test("New case asks for a title", async () => {
  await action("New case");
  assert.ok($(".modal input[name=title]"));
});
