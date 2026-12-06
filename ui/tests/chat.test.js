import assert from "node:assert/strict";
import { before, test } from "node:test";
import { stored } from "./backend.js";
import { $, $$, byText, click, goTo, key, settle, startApp, submit, text, type } from "./setup.js";

let backend;
let helpText;
before(async () => {
  backend = await startApp({
    cases: [
      { id: 1, title: "Sale, 12 Oak Street", notes: "", created_at: "2026-10-28T09:00:00", updated_at: "2026-11-02T10:00:00" },
      { id: 2, title: "Lease, Main Road", notes: "", created_at: "2026-10-20T09:00:00", updated_at: "2026-10-21T10:00:00" },
    ],
    chatRunning: [2],
  });
  ({ helpText } = await import(new URL("../js/help.js", import.meta.url).href));
});

const chips = () => $$(".case-tabs .chip").map((el) => el.textContent.replace(/\d+/g, "").trim());
const tab = (label) => click($$(".case-tabs .chip").find((el) => el.textContent.trim().startsWith(label)));
const caseItem = (title) => byText(".split.cases .list-item .title", title).parentElement;
const spinning = () => $$(".case-item").filter((el) => $(".spinner", el)).map((el) => text(".title", el));
const composer = () => $(".chat-composer textarea");
const button = (label) => byText(".chat-composer button", label);
const userTexts = () => $$(".chat-msg.user").map((el) => el.textContent);
const lastNote = () => $$(".chat-note").at(-1)?.textContent ?? null;
const thoughts = (details) => $$("div > div", details).map((el) => el.textContent);
const line = () => text(".chat-thinking");
const follows = (first, second) => Boolean(first.compareDocumentPosition(second) & Node.DOCUMENT_POSITION_FOLLOWING);

/** A chat-event from the backend, as Rust emits it. */
async function chatEvent(event, data, caseId = 1, turnId = "turn-1") {
  backend.emit("chat-event", { case_id: caseId, turn_id: turnId, event, data });
  await settle();
}

/** Types into the composer and presses Enter; the turn id the backend gave. */
async function send(message) {
  await type(composer(), message);
  await key("Enter", composer());
  return `turn-${backend.called("send_chat_message").length}`;
}

test("at startup, chat_running puts a spinner on the cases with a turn in progress", async () => {
  assert.ok(backend.called("chat_running").length > 0);
  assert.deepEqual(spinning(), ["Lease, Main Road"]);
  assert.equal($(".case-item .spinner").getAttribute("aria-label"), "The assistant is working");
  await chatEvent("done", { stopped: null }, 2, "turn-0");
  assert.deepEqual(spinning(), []);
});

test("the assistant tab is first on every case; a case opens on it once the relay offers the assistant", async () => {
  assert.equal(chips()[0], "AI assistant");
  assert.ok(text(".case-tabs .chip.active").startsWith("Files"));
  backend.db.relay.chat = true;
  backend.emit("relay-status");
  await settle();
  assert.equal(chips()[0], "AI assistant");
  assert.ok($(".case-tabs .chip.assistant svg"));
  assert.equal($(".case-tabs .chip").getAttribute("data-help"), "case.chat");
  assert.ok(helpText("case.chat"));
  assert.ok(text(".case-tabs .chip.active").startsWith("AI assistant"), "a case opens on the assistant");
});

test("the stored thread: each turn's progress collapsed, then its answer; no tool cards", async () => {
  await tab("AI assistant");
  assert.ok($(".case-tab.chat-tab"));
  assert.deepEqual(backend.called("case_chat").at(-1), { caseId: 1 });
  assert.deepEqual(userTexts(), ["Who sells and who buys?"]);
  const progress = $(".chat-reasoning");
  assert.equal(progress.open, false);
  assert.equal(text("summary", progress), "Progress");
  assert.deepEqual(thoughts(progress), ["The case has two profiles; their roles say it."]);
  assert.equal($(".chat-tool"), null, "the tool calls show only as progress");
  assert.equal($(".chat-text").textContent, "Mary Example sells, John buys.\nThere is no deed template yet.");
  assert.ok(follows(progress, $(".chat-text")), "the answer comes after the progress");
  assert.equal($(".chat-note"), null, "no summary yet");
  assert.equal(button("Send").disabled, true, "nothing to send");

  const keys = $$(".case-tab [data-help]").map((el) => el.getAttribute("data-help"));
  assert.ok(keys.includes("chat.message") && keys.includes("chat.send"));
  assert.deepEqual(keys.filter((k) => !helpText(k)), []);
});

test("Enter sends the message and clears the composer; Shift+Enter does not send", async () => {
  await type(composer(), "Fill the sale contract");
  await key("Enter", composer(), { shiftKey: true });
  assert.equal(backend.called("send_chat_message").length, 0);
  assert.equal(button("Send").disabled, false);
  await key("Enter", composer());
  assert.deepEqual(backend.called("send_chat_message").at(-1), { caseId: 1, text: "Fill the sale contract" });
  assert.equal(composer().value, "");
});

test("a turn streams in: the user's text at once, the answer as it comes, one line below it saying what goes on", async () => {
  await chatEvent("started", { text: "Fill the sale contract" });
  assert.deepEqual(spinning(), ["Sale, 12 Oak Street"]);
  assert.deepEqual(userTexts(), ["Who sells and who buys?", "Fill the sale contract"]);
  assert.equal(line(), "The assistant is working");
  assert.ok($(".chat-thinking .spinner"));
  assert.ok(button("Stop"));
  assert.ok($(".case-tabs .chip.active .spinner"), "the assistant tab spins too");

  const progressShown = $$(".chat-reasoning").length;
  await chatEvent("status", { state: "thinking" });
  assert.equal(line(), "Thinking…");
  await chatEvent("thinking", { text: "Checking which parties the template needs" });
  assert.equal(line(), "Checking which parties the template needs");
  await chatEvent("thinking", { text: "Looking up both parties' profiles" });
  assert.deepEqual($$(".chat-thinking").map((el) => el.textContent), ["Looking up both parties' profiles"], "a line replaces the last");

  await chatEvent("text_delta", { text: "Filling the contract" });
  assert.equal($$(".chat-text").at(-1).textContent, "Filling the contract");
  assert.equal(line(), "Looking up both parties' profiles", "the line stays while the turn runs");
  assert.ok(follows($$(".chat-text").at(-1), $(".chat-thinking")), "below the answer");
  assert.equal($$(".chat-reasoning").length, progressShown, "the progress collapses only when the turn ends");

  await chatEvent("tool_call", { id: "c9", name: "request_fill", input: { templates: ["oak-sale"] } });
  assert.equal($(".chat-tool"), null, "a tool call shows no card");
  await chatEvent("thinking", { text: "Opening the fill form for the sale contract" });
  assert.equal(line(), "Opening the fill form for the sale contract");
  await chatEvent("status", { state: "waiting" });
  assert.equal(line(), "Waiting for you in Blankey");
  await chatEvent("tool_done", { id: "c9", is_error: false });
  assert.equal(line(), "Opening the fill form for the sale contract");
  await chatEvent("status", { state: "compacting" });
  assert.equal(line(), "Summarizing earlier messages");
});

test("the turn goes on while another case or page is open; coming back shows it", async () => {
  backend.db.chats[2] = { summary: "The lease starts on 1 December.", messages: [stored(1, "user", [{ type: "text", text: "When does it start?" }])] };
  await click(caseItem("Lease, Main Road"));
  assert.ok(text(".case-tabs .chip.active").startsWith("AI assistant"));
  assert.deepEqual(spinning(), ["Sale, 12 Oak Street"], "only the running case spins");
  assert.equal(text(".chat-note summary"), "Earlier messages are summarized");
  assert.deepEqual(userTexts(), ["When does it start?"]);
  assert.ok(button("Send"), "this case has no turn running");

  await chatEvent("text_delta", { text: "Both parties are in the case." });
  await goTo("Documents");
  await chatEvent("tool_call", { id: "c10", name: "wait_request", input: {} });
  await goTo("Cases");
  await click(caseItem("Sale, 12 Oak Street"));
  assert.deepEqual(userTexts(), ["Who sells and who buys?", "Fill the sale contract"]);
  assert.deepEqual($$(".chat-text").slice(-2).map((el) => el.textContent), ["Filling the contract", "Both parties are in the case."], "text after a tool call is a new part");
  assert.equal(line(), "Opening the fill form for the sale contract");
  assert.ok(button("Stop"));

  backend.emit("cases-changed");
  await settle();
  assert.equal(line(), "Opening the fill form for the sale contract", "a reload keeps the live turn");
});

test("Stop asks the backend to stop the case's turn", async () => {
  await click(button("Stop"));
  assert.deepEqual(backend.called("stop_chat").at(-1), { caseId: 1 });
});

test("Escape stops the shown chat's turn, from the composer or anywhere, once nothing else is open", async () => {
  const { html } = await import(new URL("../js/lib.js", import.meta.url).href);
  const { isSheetOpen, openSheet } = await import(new URL("../js/ui/sheet.js", import.meta.url).href);
  const stops = () => backend.called("stop_chat").length;
  let before = stops();
  await key("Escape", composer());
  assert.deepEqual([stops() - before, backend.called("stop_chat").at(-1)], [1, { caseId: 1 }]);
  before = stops();
  await key("Escape", document.body);
  assert.equal(stops() - before, 1, "with the focus elsewhere too");

  openSheet(() => html`<div>A fill to check</div>`);
  await settle();
  before = stops();
  await key("Escape", document.body);
  assert.equal(isSheetOpen(), false, "the sheet closes first");
  assert.equal(stops(), before, "and the turn goes on");
});

test("a case's tab counts reload when a tool call ends, and a count that grows flashes", async () => {
  const count = (label) => $(".count", $$(".case-tabs .chip").find((el) => el.textContent.trim().startsWith(label)));
  const templates = count("Templates").textContent;
  assert.ok(!count("Templates").classList.contains("flash"));
  backend.db.templates.push({ id: "loan_agreement", name: "Loan agreement", kind: "docx", case_id: 1 });
  const fetched = backend.called("get_case").length;
  await chatEvent("tool_call", { id: "c30", name: "save_docx_template", input: {} });
  await chatEvent("tool_done", { id: "c30", is_error: false });
  assert.equal(backend.called("get_case").length, fetched + 1);
  assert.equal(count("Templates").textContent, String(Number(templates) + 1));
  assert.ok(count("Templates").classList.contains("flash"));
  assert.ok(!count("Documents").classList.contains("flash"), "only the count that grew");
});

test("done fetches the stored thread again and the spinner goes", async () => {
  backend.db.chats[1].messages.push(
    stored(5, "user", [{ type: "text", text: "Fill the sale contract" }]),
    stored(6, "assistant", [
      { type: "reasoning", text: "Checking which parties the template needs\nLooking up both parties' profiles" },
      { type: "text", text: "Filling the contract" },
      { type: "tool-call", toolCallId: "c9", toolName: "request_fill", input: { templates: ["oak-sale"] } },
      { type: "text", text: "Both parties are in the case." },
      { type: "tool-call", toolCallId: "c10", toolName: "wait_request", input: {} },
    ]),
    stored(7, "tool", [
      { type: "tool-result", toolCallId: "c9", toolName: "request_fill", output: { type: "json", value: { request_id: 4 } } },
      { type: "tool-result", toolCallId: "c10", toolName: "wait_request", output: { type: "error-json", value: { cancelled: true } } },
    ])
  );
  const fetched = backend.called("case_chat").length;
  await chatEvent("done", { stopped: "cancelled" });
  assert.equal(backend.called("case_chat").length, fetched + 1);
  assert.deepEqual(spinning(), []);
  assert.equal($(".chat-status"), null);
  assert.deepEqual(userTexts(), ["Who sells and who buys?", "Fill the sale contract"], "the turn shows once, as stored");
  assert.equal($(".chat-thinking"), null);
  assert.equal($(".chat-tool"), null);
  const progress = $$(".chat-reasoning").at(-1);
  assert.equal(progress.open, false);
  progress.open = true;
  assert.deepEqual(thoughts(progress), ["Checking which parties the template needs", "Looking up both parties' profiles"], "one line each");
  assert.deepEqual($$(".chat-text").slice(-2).map((el) => el.textContent), ["Filling the contract", "Both parties are in the case."]);
  assert.ok(follows(progress, $$(".chat-text").at(-2)));
  assert.equal(lastNote(), "Stopped");
  assert.ok(button("Send"));
});

test("each message shows when it was sent and how long its turn and its tool calls took", async () => {
  const sentAt = new Date().toISOString();
  const clock = new Date(sentAt).toLocaleTimeString("en", { hour: "2-digit", minute: "2-digit", second: "2-digit" });
  const turn = await send("Check the deed");
  await chatEvent("started", { text: "Check the deed", sent_at: sentAt }, 1, turn);
  assert.equal($$(".chat-time").at(-1).textContent, clock, "the time it was sent, until it ends");
  await chatEvent("tool_call", { id: "c20", name: "inspect_docx", input: {} }, 1, turn);
  await chatEvent("tool_done", { id: "c20", is_error: false, ms: 1200 }, 1, turn);

  const timing = { sent_at: sentAt, ms: 38200, tools: { c20: 1200 } };
  backend.db.chats[1].messages.push(
    { ...stored(8, "user", [{ type: "text", text: "Check the deed" }]), message: { role: "user", content: [{ type: "text", text: "Check the deed" }], timing } },
    stored(9, "assistant", [{ type: "tool-call", toolCallId: "c20", toolName: "inspect_docx", input: {} }, { type: "text", text: "It has three blanks." }]),
    stored(10, "tool", [{ type: "tool-result", toolCallId: "c20", toolName: "inspect_docx", output: { type: "json", value: {} } }])
  );
  await chatEvent("done", { stopped: null, timing }, 1, turn);
  assert.equal($$(".chat-time").at(-1).textContent, `${clock} · 38 s · model 37 s · tools 1.2 s`, "as stored");
  assert.equal($$(".chat-time").length, 1, "turns stored before timing show none");
});

test("a turn stopped at the step limit says how to go on", async () => {
  const turn = await send("Go on");
  await chatEvent("started", { text: "Go on" }, 1, turn);
  assert.equal(lastNote(), null, "the previous turn's note goes");
  await chatEvent("done", { stopped: "step_limit" }, 1, turn);
  assert.equal(lastNote(), "The assistant stopped after many steps; ask it to continue");
});

test("a step the relay runs again drops what it wrote; a model that never answers is named", async () => {
  const turn = await send("Who signs?");
  await chatEvent("started", { text: "Who signs?" }, 1, turn);
  await chatEvent("text_delta", { text: "The sel" }, 1, turn);
  await chatEvent("status", { state: "retrying" }, 1, turn);
  assert.equal(line(), "The model did not answer. Trying again…");
  assert.ok(!$$(".chat-text").some((el) => el.textContent === "The sel"));
  await chatEvent("text_delta", { text: "The **seller** signs." }, 1, turn);
  assert.equal($$(".chat-text").at(-1).textContent, "The seller signs.");
  assert.equal($("strong", $$(".chat-text").at(-1)).textContent, "seller", "Markdown shows as formatting");
  await chatEvent("done", { stopped: "error", error: { code: "model_timeout", message: "The model did not answer in time; try again in a moment" } }, 1, turn);
  assert.equal(text(".chat-error"), "The model did not answer in time. Try again in a moment.");
});

test("an error says what went wrong and puts the text back in the composer", async () => {
  let turn = await send("Draft the power of attorney");
  assert.equal(composer().value, "");
  await chatEvent("started", { text: "Draft the power of attorney" }, 1, turn);
  await chatEvent("error", { code: "chat_budget", message: "The month's budget is used up", ms: 3200 }, 1, turn);
  assert.equal(text(".chat-error"), "This month's assistant budget is used up after 3.2 s");
  assert.equal(composer().value, "Draft the power of attorney");
  assert.ok(!userTexts().includes("Draft the power of attorney"), "nothing of it was stored");
  assert.deepEqual(spinning(), []);
  assert.ok(button("Send"));

  turn = await send(composer().value);
  await chatEvent("started", { text: "Draft the power of attorney" }, 1, turn);
  assert.equal($(".chat-error"), null);
  await chatEvent("error", { code: "turn_exists", message: "This turn was already started" }, 1, turn);
  assert.equal(text(".chat-error"), "This turn was already started", "an unknown code shows the message");
  assert.equal(composer().value, "Draft the power of attorney");

  turn = await send(composer().value);
  await chatEvent("started", { text: "Draft the power of attorney" }, 1, turn);
  await chatEvent("error", { code: "chat_credit_used", message: "The assistant's free use is used up" }, 1, turn);
  assert.equal(text(".chat-error"), "You have used up the assistant's free use. Write to hello@blankey.io to keep using it.");
  assert.equal(composer().value, "Draft the power of attorney");
});

test("after a lock and unlock, chat_running says again which cases run", async () => {
  backend.db.chatRunning = [2];
  await click($("#lock-btn"));
  assert.equal(text(".gate h1"), "Blankey is locked");
  await type($(".gate input[name=password]"), "pw");
  await submit($(".gate form"));
  assert.ok($(".app"));
  assert.deepEqual(spinning(), ["Lease, Main Road"]);
  assert.equal(composer().value, "", "the draft went with the lock");
  await chatEvent("done", { stopped: "cancelled" }, 2, "turn-9");
  assert.deepEqual(spinning(), []);
});

test("an empty chat offers things to ask; a click sends one", async () => {
  backend.db.cases.push({ id: 3, title: "Car sale", notes: "", created_at: "2026-11-01T09:00:00", updated_at: "2026-11-01T09:00:00" });
  await goTo("Activity");
  await goTo("Cases");
  await click(caseItem("Car sale"));
  await tab("AI assistant");
  assert.equal(text(".chat-welcome"), "How can I help with this case?");
  assert.deepEqual($$(".chat-starters button").map((b) => b.textContent), [
    "Drop a document and create a template",
    "Prepare a car sale contract for a new client",
    "I'm a lawyer / notary. What can Blankey do for me?",
    "How does the AI work without seeing my clients' personal data?",
    "What should I do first?",
  ]);
  await click(byText(".chat-starters button", "What should I do first?"));
  assert.deepEqual(backend.called("send_chat_message").at(-1), { caseId: 3, text: "What should I do first?" });
});

test("with a template and a person in the case, the first thing to ask is to fill it for them", async () => {
  backend.db.caseLinks.push({ case_id: 3, profile_id: 1, role: "buyer" });
  backend.emit("cases-changed");
  await settle();
  assert.equal(text(".chat-starters button"), "Fill “NZOK request” with John's details");
});

test("the first starter asks for a document, keeps it in the case and leaves the question in the composer", async () => {
  backend.db.pickPaths = ["/Users/test/Downloads/car-sale_contract.docx"];
  await click(byText(".chat-starters button", "Drop a document and create a template"));
  assert.deepEqual(backend.called("import_case_files").at(-1), {
    caseId: 3,
    items: [{ path: "/Users/test/Downloads/car-sale_contract.docx", description: "car sale contract" }],
  });
  assert.equal($(".sheet"), null);
  assert.equal(composer().value, "Create a template from this document");
  assert.deepEqual($$(".chat-composer .chat-file-name").map((el) => el.textContent), ["car sale contract"]);
  assert.match(text(".chat-composer .chat-file .muted"), /^Word · /);
  await click($(".chat-composer .chat-file .remove"));
  assert.equal($(".chat-composer .chat-file"), null);
  assert.ok(backend.db.collected.some((f) => f.name === "car-sale_contract.docx"), "left out of the message, still in the case");
  await type(composer(), "");
});

test("files dropped on the chat go into the case and with the next message, as blocks", async () => {
  document.elementFromPoint = () => $(".case-tab");
  const imports = backend.called("import_case_files").length;
  backend.emit("tauri://drag-drop", { paths: ["/Users/test/lease-draft.pdf", "/Users/test/id.jpg"], position: { x: 1, y: 1 } });
  await settle();
  assert.equal($(".sheet"), null, "no Import sheet");
  assert.equal(backend.called("import_case_files").length, imports + 1);
  assert.deepEqual($$(".chat-composer .chat-file-name").map((el) => el.textContent), ["lease draft", "id"]);
  assert.equal(button("Send").disabled, false, "files alone can be sent");
  const ids = ["lease-draft.pdf", "id.jpg"].map((name) => backend.db.collected.find((f) => f.name === name).id);
  const files = ids.map((id) => backend.db.collected.find((f) => f.id === id));

  const turn = await send("What is in these?");
  assert.deepEqual(backend.called("send_chat_message").at(-1), { caseId: 3, text: "What is in these?", files: ids });
  assert.equal($(".chat-composer .chat-file"), null);
  await chatEvent("started", { text: "What is in these?", files, sent_at: "2026-11-03T10:00:00" }, 3, turn);
  assert.deepEqual($$(".chat-thread .chat-files.sent .chat-file-name").map((el) => el.textContent), ["lease draft", "id"]);

  await chatEvent("error", { code: "lost", message: "Lost" }, 3, turn);
  assert.equal(composer().value, "What is in these?");
  assert.equal($$(".chat-composer .chat-file").length, 2, "an unsent message gets its files back");
  await click($$(".chat-composer .chat-file .remove")[0]);
  await click($(".chat-composer .chat-file .remove"));
  await type(composer(), "");

  backend.db.chats[3] = { messages: [{ seq: 1, message: { role: "user", content: [], files: [files[0]], timing: null } }], summary: null };
  await tab("Files");
  await tab("AI assistant");
  assert.deepEqual($$(".chat-thread .chat-files.sent .chat-file-name").map((el) => el.textContent), ["lease draft"], "stored with the message");
  assert.equal($(".chat-msg.user"), null, "sent without text");

  await click($(".chat-thread .chat-file"));
  assert.ok(text(".case-tabs .chip.active").startsWith("AI assistant"), "a click opens the file over the chat");
  assert.equal(backend.called("case_file_preview").at(-1).id, files[0].id);
  await key("Escape");
});

test("when the relay stops offering the assistant, its tab says how to get it", async () => {
  backend.db.relay.chat = false;
  backend.emit("relay-status");
  await settle();
  await tab("AI assistant");
  assert.equal($(".chat-composer"), null);
  assert.equal(text(".offer h3"), "Try the built-in assistant");
  assert.ok(!text(".offer").includes("Create a profile"), "already signed in to Blankey Online");
  assert.ok(text(".offer").includes("hello@blankey.io"));
  assert.ok(helpText("case.offer"));
});
