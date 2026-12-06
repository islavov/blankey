import assert from "node:assert/strict";
import { before, test } from "node:test";
import { seed } from "./backend.js";
import { $, $$, byText, click, startApp, text } from "./setup.js";

let backend;
const signedOut = { ...seed().relay, signed_in: false, state: "signed_out", account: null, chat: false };

before(async () => {
  backend = await startApp({ firstUse: "wizard", relay: signedOut });
});

/** Skip, bottom right, then the dialog's Continue anyway. */
async function skip() {
  await click($(".welcome-skip"));
  await click(byText(".modal button", "Continue anyway"));
}

test("Skip first says what is lost; Create the account stays on the email step", async () => {
  assert.equal(text(".gate h1"), "Register for Blankey Online");
  await click(byText(".welcome-skip", "Skip"));
  assert.equal(text(".modal h3"), "Continue without an account?");
  assert.equal(
    $(".modal-card .muted").textContent,
    [
      "Without an account:",
      "• your cases have no AI assistant",
      "• ID cards are not read into profiles",
      "• there are no links that collect details and files from your clients",
      "• claude.ai and ChatGPT cannot reach Blankey",
      "",
      "Your data stays encrypted on this computer either way. You can sign in later in Settings.",
    ].join("\n")
  );
  const calls = backend.calls.length;
  await click(byText(".modal button", "Create the account"));
  assert.equal($(".modal"), null);
  assert.equal(text(".gate h1"), "Register for Blankey Online");
  assert.equal(backend.calls.length, calls, "nothing is asked of the backend");
});

test("offline, the wizard connects an assistant on this computer", async () => {
  await skip();
  assert.equal(text(".gate h1"), "Connect an AI assistant");
  assert.equal(text("#welcome-mcp"), "http://127.0.0.1:8765/mcp");
  assert.equal($(".welcome-skip"), null);

  await click(byText(".welcome-agents button", "Claude Desktop"));
  assert.equal(backend.called("connect_claude_desktop").length, 1);
  assert.equal(text("#toast"), "Blankey was added to claude_desktop_config.json. Restart Claude Desktop to see it.");

  // ChatGPT has no way to a server on this computer: it is sent to Blankey Online
  await click(byText(".welcome-agents button", "ChatGPT"));
  await click(byText("#welcome-chatgpt button", "Sign in to Blankey Online"));
  assert.equal(text(".gate h1"), "Register for Blankey Online");
  assert.ok($("#welcome-email"));
  await skip();
});

test("Back returns to the email step, Continue goes on to Cases", async () => {
  await click(byText(".welcome-actions button", "Back"));
  assert.equal(text(".gate h1"), "Register for Blankey Online");
  await skip();
  await click(byText(".welcome-actions button", "Continue"));
  assert.deepEqual(backend.called("first_use_set").at(-1), { stage: "case" });
  assert.ok($(".app"));
});

test("a first case from the user's own document is named after the file and ends the first use", async () => {
  backend.db.pickPaths = ["/Users/test/Downloads/car_sale-contract.docx"];
  await click(byText(".start button", "Choose a file"));
  assert.deepEqual(backend.called("create_case").at(-1), { title: "car sale contract" });
  assert.equal(backend.called("import_case_files").at(-1).items[0].path, "/Users/test/Downloads/car_sale-contract.docx");
  assert.deepEqual(backend.called("first_use_set").at(-1), { stage: null });
  assert.equal($(".case-title").value, "car sale contract");
  assert.equal($(".guide"), null, "a case of the user's own has no guide");
  assert.ok(text(".case-tabs .chip.active").startsWith("Files"), "without the assistant a case opens on its files");
  assert.equal(backend.called("create_sample_case").length, 0);
});
