# Changelog

## Unreleased

- Install: Blankey runs on Intel Macs too, with its own DMG that updates itself like the Apple Silicon one.
- Beta: a "Beta" tag at the top of the sidebar and on the logo of the lock and first-use screens. Its help says
  Blankey is still being built and some things may not work as they should yet.

## 0.6.0

- First use: after the recovery key, Blankey asks you to register for Blankey Online with your email. A 6-digit
  code comes by email and is typed into Blankey, with no browser, and the right code goes straight to Cases with the
  AI assistant on in every case. "Skip" in the corner first says what a workspace without an account goes without.
- AI assistant: a case without it offers to register for Blankey Online. Once its free use is used up, the case and
  the chat say so and how to ask for more.
- Start: when Blankey cannot open its data, it says why and quits instead of closing at once without a word. Data
  saved by a newer version asks you to install the latest one, with a button to its download page.

## 0.5.0

- Privacy: an assistant on the same computer finds no readable copy of a case file or a document in Blankey's
  folder. A file is decrypted only while one tool call or one preview reads it, and a trial render of a template
  comes back in the assistant's tool result instead of as a file.
- Privacy: an assistant on the same computer asks before it reads a case file or a file from your folders, as
  assistants over Blankey Online already did. The request shows the file with the personal data that will be hidden,
  where you can hide more or less before you allow it.
- First use: the Cases page with no case on it offers the sample case or a start from your own document: drop it,
  and a case named after the file holds it. A sample case has a guide on top that shows the steps to a first
  document and the prompt to give the assistant in each, to send to the built-in assistant or copy for your own.
  The guide follows what the case holds, so it moves whichever assistant does the work, and can be hidden.
- AI assistant: its tab shows on every case. Without the built-in assistant it says how to get early access.
- Cases: an empty tab says what goes there and offers the way: add a client by hand, scan an ID card or ask for the
  details through a secure link (the last two with Blankey Online), ask the assistant for a template, fill a
  document. A link asked for from a case puts the profile and the files it receives into that case.
- AI assistant: the Markdown in its answers shows as formatting: bold, italic, code, headings, lists and code
  blocks.
- AI assistant: an empty chat opens with first questions a new user can act on (what Blankey does for a lawyer or
  notary, how the assistant works without seeing personal data, what to do first), and, once the case has a
  template and a person, "Fill … with …'s details". "Drop a document and create a template" asks for the document.
- AI assistant: files dropped on the chat go straight into the case and with the next message, shown as blocks
  with the file's name, type and size. The assistant is told which files they are, never their content.
- Workspaces: separate sets of profiles, cases, templates and documents, each with its own master password and its
  own Blankey Online sign-in. The lock screen names the open one; its menu opens another one, which restarts
  Blankey into it, or adds a new one. Language, updates and the other app settings are shared. What Blankey held
  so far is the first workspace, "Personal".
- Local backup: Settings saves the open workspace as one `.blankey` file, encrypted with its master password.
  "Restore from backup…" on the lock screen brings it back as a workspace, on this or another computer, and it opens with the
  password it was backed up with. Nothing else is changed by a restore.
- A workspace can be deleted for good in Settings, after its master password; the only one left cannot.
- Beta data collection: while Blankey is in beta it also shares which features are used (the pages opened and the
  kind of each action, never names, contents or ids), a recording of how the app is clicked through with all text,
  inputs, pictures and documents left out, and the approximate location. It goes under the random id of the
  anonymous statistics, with the account's email while signed in to Blankey Online. "Disable BETA data collection"
  in Settings turns it off.

## 0.4.2

- Filling: a profile key that has other keys under it, such as `name` beside `name.first`, fills its own value and
  no longer a list of the keys under it. A template that reads `address` when the profile only has `address.city`
  is reported as missing that field.
- Generating: new documents no longer open in their apps. Blankey goes to the documents instead, the Documents tab
  of the case or the Documents page, and marks the ones just made.

## 0.4.1

- Updates: while a new version is still being built, checking for updates no longer says it failed.
- Profiles: Edit as CSV, above the fields, shows them as text, one field per line, to copy them into another profile.
  Repeated keys and other bad lines are listed before anything is saved.

## 0.4.0

- First use: after the recovery key, a welcome shows what Blankey Online adds and lets you sign in, or stay offline
  and connect Claude Desktop with one click. The Cases page then offers a sample case: an invented loan contract and
  the two people in it, in your language, with what to ask the assistant to get a first document. The language can be
  picked top right from the first screen on. Vaults you already have see none of this.
- Known documents: with a Blankey Online account, a scan or photo of an ID card or a registration certificate
  imported into a case is read on this computer and becomes a profile of the case. Opening the file shows the profile
  beside it, with a box on each value that was read. Settings shows the state of document recognition.
- Files and documents open inside Blankey: Word, PDF and images show in a viewer that prints; other file types still
  open in their own apps. A case file can be renamed.
- Files are recognized by their content, not their name. An old Word file (.doc) is converted to .docx on import, with
  LibreOffice when it is installed or macOS's own converter, so the assistant can read it.
- Dropped files land only on the open case, which shows a frame while you drag. Hold them over another case for two
  seconds and it opens. The empty Files tab is a drop zone; a click on it opens Import.
- The assistant in a case: the tab is called AI assistant and is where a case opens. An empty chat offers questions
  to start with. A model step that fails is tried again, and the chat says so; a model that fails or stays silent is
  named in the error.
- Forms: a problem shows under its own field, and a refused save keeps what you typed. An EGN field also takes a
  ЛНЧ, and says whether the number is too short or has a mistyped digit.
- Profiles: an eye beside each value shows that one value. Copy on a collection link confirms on the button.
- Fixed: signing in to or out of Blankey Online could undo a language picked in Settings in the same session.

## 0.3.1

- A profile you create through the assistant's form, or from a collection link submission, now counts as a profile
  created in the numbers Blankey Online shows on your Activity page, like one made on the Profiles page.

## 0.3.0

- Cases: Blankey opens on Cases. A case keeps one matter together: its people with their roles, the files you import
  for it (drop them on the window and say what each one is), and the templates, fill sets and documents made for it.
  Profiles and templates made in a case stay in it until you make them global. Copy link gives the assistant the case
  to work in.
- The assistant in a case: on accounts that have it, a case has a Chat tab where the assistant sets up the parties,
  makes templates from the case's documents and fills them. It sees the case and the profiles' field names, never the
  values: personal values in documents reach it masked, and you check every fill in the form. While it works, a line
  says what it is doing; when it is done, its steps fold into Progress above its answer. Each message shows when it
  was sent and how long the answer took. Esc stops it. The case's tab counts update as it adds things, and flash.
- Fill form: click a blank to type a value right away, or pick a profile field, the template default or the
  assistant's suggestion from the list under it; typing narrows the list. The assistant suggests values for blanks no
  profile holds (dates, amounts, places), so fewer are left to type.
- Word templates: rows of dots or underscores are blanks, replaced whole, and the labels and hints around them stay
  ("(трите имена)"). The assistant can also remove a line or words from a template.
- Settings: the Connections page is now Settings, behind the cog next to the theme switch, with the MCP server status
  and a language for this computer (Default, English, Български) that the online account does not override.
- Help: a box in the sidebar explains what the pointer is over, and what each page is for. Close it with its ✕; turn
  it on again in Settings.
- Files you collect or add for a profile are kept with it, under its fields (Add files…); Documents lists generated
  documents only. Fill set export and import are gone.
- This version upgrades the vault: Blankey 0.2.7 or older cannot open it afterwards.

## 0.2.7

- Personal data stays out of the assistant's view: when it reads a Word file or a PDF from your folders or one you
  share, names, ID numbers (EGN, LNCh, EIK, IBAN and others), addresses, phones and emails come through masked with
  their shape kept, like `Xxxx Xxxxxx` or `##########`, and are blacked out on page images. The assistant still makes
  templates from them; the values are filled in only on your computer.
- Personal data… on a file under Templates, Folders, and the same review when the assistant asks for a file, shows
  what stays hidden. Select text to hide it too, step through a value's places, make a value visible to the assistant,
  or remove it from the list as not personal. Your corrections are kept per file, encrypted in the vault.
- A file you choose for the assistant is shared only after you review it (Choose file…, then Share).
- The window, the menu bar icon and the MCP server no longer wait for a keychain prompt at startup; the vault unlocks
  when you allow access.

## 0.2.6

- Automatic updates: Blankey looks for a new version shortly after launch and every six hours. On macOS and Windows it
  downloads the update in the background and offers "Restart to update" in the menu and on the Connections page; the
  restart locks the vault. Linux packages say a new version is out and link to its release. Turn the checks off on the
  Connections page (Updates); Check now works either way.
- On macOS the first launch after an update may ask for keychain access again before Touch ID unlock works, as after a
  manual reinstall: the app is signed ad hoc, so each build has a new signature.
- check_bindings checks real values only for plain `{{ role.key }}` bindings and never evaluates computed expressions
  on vault data; it no longer reports fit ratios or missing glyphs.
- Agents on Blankey Online (claude.ai) ask before reading a file from your template folders: `request_file` with
  `source: "lib:<id>"` shows the file, and you allow it. Local agents read them directly as before.
- The fill window's preview no longer shows large boxes over blanks that have no value yet.

## 0.2.5

- Template bindings written as plain text (`buyer.name` instead of `{{ buyer.name }}`) are refused when a template is
  saved, and check_bindings reports existing ones as `literal` instead of ok.
- request_fill refuses to open the fill form while a variable would start from a template default that gives no vault
  value, and lists the profile keys to map in paths; `allow_defaults: true` opens it anyway. The MCP instructions and
  the collection link's next step tell the assistant to map every variable to a profile key before filling.

## 0.2.4

- macOS no longer calls a downloaded Blankey damaged: the whole app is signed (ad hoc), so macOS asks once to open an
  app from an unverified developer (System Settings, Privacy & Security, Open Anyway).
- The window no longer stays white while macOS asks for keychain access during quick unlock.

## 0.2.3

- Anonymous usage statistics: a minute after launch and then every hour, Blankey posts to the official relay how
  many profiles and templates it holds and, by month, how many documents it generated, templates and fill sets it
  saved and profiles it created, with its version, platform and a random install id. Nothing about the documents,
  profiles or templates themselves is sent. Turn it off on the Connections page (Statistics).
- Signed in to Blankey Online, the app reports the same monthly numbers for the device after each connect and every
  hour.

## 0.2.2

- Collection links can be deleted: the link stops working and goes away with whatever it received that was not saved;
  saved values and kept files stay. The links table shows one line per link; the fields, the full link and Copy are
  in the panel beside it. Small files show in KB.
- The Blankey Online account sits on its own line above the MCP status, with the full email; hovering it shows the
  connection's state.

## 0.2.1

- Agents are told where collection link answers go: once the user saves a submission into a profile, they fill
  documents from that profile (`describe_profile`, `request_fill`) and never ask the user to paste the values into
  the chat. `list_collection_links` adds `saved_into` (profile ids) and `next`, the next step in plain words.
- First release with installers for the 0.2 line: the 0.2.0 macOS build failed in CI (the release workflow now
  installs its build tools with the workflow token).

## 0.2.0

- Collection links (Vault → Collection links): a short link to a web form on the relay where someone else types the
  fields of a profile and attaches files, up to 50 MB each. What they send is encrypted in their browser to this
  computer and arrives even while Blankey is locked or offline. Review it on Activity or beside the link, save it
  into a profile, and open or export its files; it stays until you discard it. Kept files are encrypted in the vault
  and listed on Documents. Filter links by what waits for review, and search them.
- Agents can draft collection links (`create_collection_link`, confirmed in the app) and list them
  (`list_collection_links`); they never see what was sent.
- Signing in to a relay asks for its `device_resource`, for relays that keep the app's tokens apart from agents'.
- Every `mcp-*` header is forwarded to the MCP server, so MCP 2026-07-28 clients such as ChatGPT can connect
  through a relay.
- The vault moves to schema 7. Blankey 0.1.0 cannot open a vault that 0.2.0 has opened.

## 0.1.0

First release.

- Encrypted vault: AES-GCM per field, Argon2id password, recovery key, optional Touch ID unlock
- Templates from Word documents, fillable PDFs and Typst
- Fill sets: every blank mapped to a vault field, a typed value or a default, with a live document preview
- MCP server over HTTP for Claude Code, Codex and others; stdio bridge for Claude Desktop
- Tray app for macOS, Windows and Linux
- Connect web agents such as claude.ai through a relay: sign in from the tray or the new Connections page, allow
  each agent in the app, revoke it any time. Custom relays are supported (relay protocol v1, `relay/README.md`).
- `config.toml` is read as TOML; new keys `relay_enabled` and `relay_url`.
- Typst templates no longer download packages while rendering real data: a template could build a package name
  from a vault value and send it to the package registry. Only example renders download; real renders use the cache.
- `.rpm` packages for Fedora and RHEL 10 clones, built by the release workflow next to the `.deb`.
