import { readFileSync } from "node:fs";

// A fake Tauri backend: the commands the UI invokes, over an in-memory vault. Tests read `calls` and change `db`.

const PAGE_IMAGE = "data:image/png;base64,iVBORw0KGgo=";

export const pagesPreview = {
  type: "pages",
  names: ["name", "egn"],
  pages: [{ image: PAGE_IMAGE, width: 612, height: 792, boxes: { name: [[150, 670, 400, 700]], egn: [[150, 570, 300, 600]] } }],
};

export const htmlPreview = {
  type: "html",
  names: ["who", "amount"],
  html: '<p>Between <span class="blank" data-var="who">who</span> and the bank: <span class="blank empty" data-var="amount">amount</span></p>',
};

export const reviewText = "Tenant Jane Example, card 77-ABC, rent 30 days. Signed: Jane Example";
// what detection finds: one name, at both its places
const detected = [{ id: "pii:1", value: "Jane Example" }];

/** A message of a case's thread as case_chat returns it: the AI SDK message as stored. */
export const stored = (seq, role, content) => ({ seq, created_at: "2026-11-02T10:00:00", message: { role, content } });

/** A stored thread: a question, the assistant's reasoning and two tool calls (one failed), then its answer. */
export const chatThread = () => ({
  summary: null,
  messages: [
    stored(1, "user", [{ type: "text", text: "Who sells and who buys?" }]),
    stored(2, "assistant", [
      { type: "reasoning", text: "The case has two profiles; their roles say it." },
      { type: "tool-call", toolCallId: "call-1", toolName: "find_profiles", input: { query: "Mary" } },
      { type: "tool-call", toolCallId: "call-2", toolName: "get_template", input: { id: "deed" } },
    ]),
    stored(3, "tool", [
      { type: "tool-result", toolCallId: "call-1", toolName: "find_profiles", output: { type: "json", value: [{ id: 3, name: "Mary Example" }] } },
      { type: "tool-result", toolCallId: "call-2", toolName: "get_template", output: { type: "error-text", value: "Unknown template deed" } },
    ]),
    stored(4, "assistant", [{ type: "text", text: "Mary Example sells, John buys.\nThere is no deed template yet." }]),
  ],
});

// the sample cases the backend ships, with the steps of each one's guide
const SAMPLES = [
  {
    id: "loan",
    title: "Sample: loan contract",
    description: "An invented loan contract and two invented people. About 2 minutes.",
    guide: [
      {
        title: "Ask for a template",
        heading: "Ask the assistant for a template",
        text: "It marks the blanks in Loan contract.docx, so the contract can be filled in again for other people.",
        prompt: "Make a template from the sample contract in this case",
        action: null,
        done: { templates: 1 },
      },
      {
        title: "Ask to fill it in",
        heading: "Ask to fill it in",
        text: "The template is ready. The assistant picks where each value comes from, without seeing the values.",
        prompt: "Fill in the contract for the lender and the borrower",
        action: null,
        done: { requests: 1, fill_sets: 1 },
      },
      {
        title: "Check and generate",
        heading: "Check the values and generate",
        text: "Blankey shows the filled contract for you to check. Fix anything that looks wrong, then press Save and Generate.",
        prompt: null,
        action: "open_fill",
        done: { documents: 1 },
      },
    ],
  },
];

/** The guide of a sample case as get_case gives it: the current step is one past the last step that is done. */
function guideOf(found, counts) {
  const sample = SAMPLES.find((s) => s.id === found.sample_id);
  if (!sample || found.guide_hidden) return null;
  const reached = { ...counts, requests: counts.activity };
  const done = sample.guide.map((step) => Object.entries(step.done).some(([name, n]) => reached[name] >= n));
  return { sample: sample.id, step: done.lastIndexOf(true) + 1, steps: sample.guide.map(({ done: _, ...step }) => step) };
}

export function seed() {
  return {
    initialized: true,
    unlocked: true,
    // the first-use stage: "wizard", "case" or null when done
    firstUse: null,
    keyring: true,
    password: "pw",
    // the open workspace and all of them; `fresh` marks one whose vault is not created yet
    workspace: "default",
    workspaces: [{ id: "default", name: "Personal", kind: "local" }],
    profiles: [
      { id: 1, name: "John", kind: "person" },
      { id: 2, name: "Acme", kind: "company" },
    ],
    fields: {
      1: [
        { key: "name", label: "Full name", type: "text", value: "John Watson" },
        { key: "egn", label: "EGN", type: "egn", value: "" },
      ],
      2: [],
    },
    sets: [{ id: 1, name: "acme", templates: ["nzok"], profiles: ["John"], updated_at: "2026-10-10T10:00:00" }],
    docs: [
      { id: 1, title: "NZOK (acme)", template_id: "nzok", filename: "nzok.pdf", pages: 2, created_at: "2026-10-10T10:00:00" },
      { id: 2, title: "Loan (acme)", template_id: "loan", filename: "loan.docx", pages: 0, created_at: "2026-10-10T11:00:00" },
    ],
    templates: [
      { id: "nzok", name: "NZOK request", kind: "pdf_form", blanks: 2, used_by: ["acme"], description: "Data subject request" },
      { id: "loan", name: "Loan contract", kind: "docx", blanks: 2, used_by: [], description: "" },
    ],
    roots: [{ id: 1, path: "/Users/test/Forms", files: 2, added_at: "2026-10-18T09:00:00+00:00" }],
    libraryFiles: [
      { id: 4, root_id: 1, rel_path: "Leases/Lease agreement.docx", kind: "docx", title: "", category: "lease", tags: ["leases"], readiness: "blanks", fields: 0, blanks: 6, pages: null, missing: false },
      { id: 5, root_id: 1, rel_path: "Application.pdf", kind: "pdf", title: "Application for a permit", category: null, tags: [], readiness: "ready", fields: 4, blanks: 0, pages: 1, missing: false },
    ],
    requests: [],
    // done requests; pending ones come from `requests`
    activity: [{ id: 6, label: "Fill", details: "acme", outcome: "generated", status: "done", time: "2026-10-09T10:00", kind: "fill", document_ids: [1], fill_set_id: 1 }],
    cases: [],
    // {case_id, profile_id, role}
    caseLinks: [],
    links: [
      {
        link_id: "XchaBj2",
        url: "https://relay.blankey.io/s/XchaBj2#k4Fp9QzR2mWx7aLc",
        title: "Tenant details",
        profile_id: 1,
        new_profile: null,
        created_at: "2026-10-17T09:00:00+00:00",
        expires_at: "2026-10-24T09:00:00Z",
        max_submissions: 3,
        state: "open",
        submissions: 2,
        pending: 1,
        last_received: "2026-10-17T12:00:00+00:00",
        fields: ["Full name", "Email"],
        profile_name: "John",
      },
    ],
    linkSubmissions: [
      { sid: "s-2", link_id: "XchaBj2", request_id: 12, size: 4096, received_at: "2026-10-17T12:00:00+00:00", status: "pending", handled_at: null, profile_id: null, profile_name: null },
      { sid: "s-1", link_id: "XchaBj2", request_id: 11, size: 2048, received_at: "2026-10-16T10:00:00+00:00", status: "saved", handled_at: "2026-10-16T10:05:00+00:00", profile_id: 1, profile_name: "John" },
    ],
    collected: [],
    // file id -> what Blankey read in a recognized file: [{key, label, type, read, status, box}]
    reads: {},
    // set to {delay, of: (file) => {doctype, document, profile: {name, kind}, fields, reads} | null}: imports are read
    reading: null,
    // case id -> {messages, summary}, as case_chat returns them
    chats: { 1: chatThread() },
    // the cases with a turn in progress
    chatRunning: [],
    submissions: {},
    previewDelay: 0,
    telemetry: true,
    betaData: true,
    update: { current: "0.2.5", auto: true, state: "idle" },
    // the document config set from the relay; state "none" without one
    docConfigs: { state: "valid", version: "f1e8fcc63b0f697c", checked_at: "2026-11-14T18:30:00Z", documents: 3, skipped: 0 },
    relay: {
      url: "https://relay.blankey.io",
      official: true,
      signed_in: true,
      account: "you@example.com",
      state: "connected",
      message: "",
      account_url: "https://relay.blankey.io/account",
      // the relay offers the case chat and the account has it
      chat: false,
      // the account's sign-up credit is spent and staff have not turned the chat on
      credit_used: false,
      mcp_url: "https://relay.blankey.io/mcp",
      grants: [
        { grant_id: "g-1", relay_url: "https://relay.blankey.io", client_name: "Claude", redirect_host: "claude.ai", accepted_at: "2026-10-11T09:30:00+00:00", on_relay: true },
      ],
    },
  };
}

export const fillRequest = (id = 7) => ({
  id,
  kind: "fill",
  payload: { reason: "Fill the NZOK form", templates: ["nzok", "loan"], profiles: { applicant: 1 } },
});

export const profileInputRequest = (id = 8) => ({
  id,
  kind: "profile_input",
  payload: {
    reason: "Need contact details",
    profile_id: 1,
    fields: [
      { key: "email", label: "Email", type: "email", required: true },
      { key: "vip", label: "VIP", type: "bool", hint: "Priority customer" },
    ],
  },
});

export const submissionRequest = (id = 12) => ({ id, kind: "link_submission", payload: { link_id: "XchaBj2", sid: "s-1", reason: "Submission for Tenant details" } });

export const submission = (id = 12, sid = "s-2", status = "pending") => ({
  sid,
  request_id: id,
  status,
  received_at: "2026-10-17T12:00:00+00:00",
  handled_at: status === "saved" ? "2026-10-17T12:05:00+00:00" : null,
  profile_id: status === "saved" ? 1 : null,
  link: { link_id: "XchaBj2", title: "Tenant details", profile_id: null, new_profile: "New tenant" },
  fields: [
    { key: "name", label: "Full name", type: "text", hint: "", required: true },
    { key: "pets", label: "Pets", type: "bool", hint: "", required: false },
  ],
  values: { name: "Jane Roe", pets: "yes" },
  files: [
    { index: 0, name: "id-card.png", type: "image/png", size: 2048, thumbnail: "data:image/png;base64,iVBORw0KGgo=" },
    { index: 1, name: "payslip.pdf", type: "application/pdf", size: 3 * 1024 * 1024, thumbnail: null },
  ],
  submitted_at: "2026-10-17T12:00:00.000Z",
});

export const linkRequest = (id = 14) => ({
  id,
  kind: "collection_link",
  payload: {
    reason: "Collect the tenant's contact details",
    title: "Contact details",
    profile_id: 1,
    fields: [
      { key: "name", label: "Name", type: "text", required: true },
      { key: "phone", label: "Phone", type: "text" },
    ],
    max_files: 0,
    expires_days: 30,
    max_submissions: 1,
  },
});

export const fileRequest = (id = 10) => ({ id, kind: "file", payload: { kind: "pdf", reason: "The blank NZOK form" } });
export const libraryRequest = (id = 13) => ({
  id,
  kind: "file",
  payload: { kind: "docx", reason: "Make a lease template", source: "lib:4", path: "Leases/Lease agreement.docx" },
});

const fillSession = (db, args) => ({
  request_id: args.request_id,
  reason: args.request_id ? "Fill the NZOK form" : "",
  fill_set_id: args.fill_set_id,
  name: "acme",
  templates: [
    { id: "nzok", name: "NZOK request", kind: "pdf_form" },
    { id: "loan", name: "Loan contract", kind: "docx" },
  ],
  roles: { applicant: "The person" },
  profiles: { applicant: 1 },
  // the profiles the form offers: global ones, and in a case the case's own
  all_profiles: db.profiles.filter((p) => p.global !== false || db.caseLinks.some((l) => l.case_id === args.case_id && l.profile_id === p.id)),
  case_id: args.case_id ?? null,
  vars: [
    { name: "name", label: "Name", defaults: { nzok: "{{ applicant.name }}" }, contexts: [["nzok", "Name: ___"]] },
    { name: "egn", label: "EGN", defaults: { nzok: "{{ applicant.egn }}" }, contexts: [] },
    { name: "who", label: "Borrower", defaults: { loan: "{{ applicant.name }}" }, contexts: [] },
    { name: "amount", label: "Amount", defaults: {}, contexts: [] },
  ],
  bindings: Object.fromEntries(Object.keys(args.ask || {}).map((name) => [name, { value: "" }])),
  suggested_values: { amount: "34 000" },
  ask: args.ask || {},
});

function evaluate({ bindings, profiles }) {
  const value = (name, fallback) => {
    const b = bindings[name];
    if (b?.path) return b.profile ? `from ${b.profile}:${b.path}` : `from ${b.path}`;
    return b?.value ?? fallback;
  };
  const row = (name, fallback) => {
    const v = value(name, fallback);
    return { value: v, empty: !v, default_value: fallback };
  };
  const rows = { name: row("name", "John Watson"), egn: row("egn", ""), who: row("who", "John Watson"), amount: row("amount", "") };
  const sources = profiles.applicant
    ? { applicant: [{ path: "applicant.name", value: "John Watson" }, { path: "applicant.egn", value: "" }] }
    : {};
  for (const b of Object.values(bindings)) {
    if (b?.profile) sources[`profile:${b.profile}`] = [{ path: b.path, value: `from ${b.profile}:${b.path}`, profile: b.profile }];
  }
  const readsRole = Object.keys(rows).some((k) => !bindings[k] || bindings[k].default || (bindings[k].path && !bindings[k].profile));
  return { sources, rows, empty: Object.keys(rows).filter((k) => rows[k].empty), used_roles: readsRole ? ["applicant"] : [] };
}

export function createBackend(db = seed()) {
  const calls = [];
  const listeners = {};
  const emit = (name, payload) => (listeners[name] || []).forEach((listener) => listener({ payload }));
  const removeRequest = (id) => (db.requests = db.requests.filter((r) => r.id !== id));

  const caseTitle = (id) => db.cases.find((c) => c.id === id)?.title ?? null;
  /** Two new documents, in the case if any; returns their ids. */
  const generate = (caseId) => {
    const next = Math.max(0, ...db.docs.map((d) => d.id)) + 1;
    const made = [
      { id: next, title: "NZOK (acme)", template_id: "nzok", filename: "nzok.pdf", pages: 2 },
      { id: next + 1, title: "Loan (acme)", template_id: "loan", filename: "loan.docx", pages: 0 },
    ];
    db.docs.push(...made.map((d) => ({ ...d, case_id: caseId ?? null, created_at: "2026-10-26T10:00:00" })));
    return made.map((d) => d.id);
  };

  // with a case: its rows; without one: every row, labelled with its case
  const inCase = (rows, caseId) =>
    caseId == null ? rows.map((r) => ({ ...r, case_id: r.case_id ?? null, case_title: caseTitle(r.case_id) })) : rows.filter((r) => r.case_id === caseId);
  // what the real backend does after an import: each file is read, and a known document becomes a profile of the case
  const readImported = (files) => {
    if (db.docConfigs.state !== "valid") return;
    files.forEach((file) => (file.reading = true));
    setTimeout(() => {
      for (const file of files) {
        file.reading = false;
        const found = db.reading.of(file);
        if (!found) continue;
        const id = nextId(db.profiles);
        db.profiles.push({ id, ...found.profile, global: false });
        db.fields[id] = found.fields;
        db.caseLinks.push({ case_id: file.case_id, profile_id: id, role: "" });
        db.reads[file.id] = found.reads;
        Object.assign(file, { doctype: found.doctype, document: found.document, profile_id: id, profile_name: found.profile.name });
      }
      emit("cases-changed");
    }, db.reading.delay);
  };
  const linksOf = (caseId) => db.caseLinks.filter((l) => l.case_id === caseId);
  const casesOf = (profileId) => db.caseLinks.filter((l) => l.profile_id === profileId);
  const nextId = (rows) => Math.max(0, ...rows.map((r) => r.id)) + 1;
  const touch = (caseId) => {
    const found = db.cases.find((c) => c.id === caseId);
    if (found) found.updated_at = now();
  };
  const deleteProfile = (id) => {
    db.profiles = db.profiles.filter((p) => p.id !== id);
    db.caseLinks = db.caseLinks.filter((l) => l.profile_id !== id);
    db.collected = db.collected.filter((f) => f.profile_id !== id || f.case_id != null);
  };

  const currentWorkspace = () => db.workspaces.find((w) => w.id === db.workspace);
  // stands in for the relaunch into another workspace: it comes up locked
  const openWorkspace = (id) => {
    db.workspace = id;
    db.unlocked = false;
    emit("vault-locked");
  };
  const addWorkspace = (name, fresh) => {
    const id = `w-${db.workspaces.length + 1}`;
    db.workspaces.push({ id, name, kind: "local", ...(fresh ? { fresh } : {}) });
    openWorkspace(id);
  };

  const handlers = {
    status: () => ({
      workspace: db.workspace,
      workspaces: db.workspaces.map(({ id, name, kind }) => ({ id, name, kind })),
      initialized: db.initialized && !currentWorkspace().fresh,
      unlocked: db.unlocked,
      pending: db.requests.length,
      keyring_enabled: db.keyring,
      biometric: true,
      data_dir: "/data",
      mcp_url: "http://127.0.0.1:8765/mcp",
      mcp_running: true,
      field_types: ["text", "date", "egn", "email", "bool"],
      language: db.deviceLanguage || db.language || "en",
      device_language: db.deviceLanguage ?? null,
      languages: { en: "English", bg: "Български" },
      first_use: db.firstUse,
    }),
    workspace_switch: ({ id }) => {
      if (!db.workspaces.some((w) => w.id === id)) throw "unknown workspace";
      openWorkspace(id);
    },
    workspace_create: ({ name }) => addWorkspace(name, true),
    workspace_restore: ({ name, password }) => {
      if (password !== db.password) throw "Wrong password.";
      addWorkspace(name, false);
    },
    workspace_delete: ({ password }) => {
      if (db.workspaces.length < 2) throw "The only workspace cannot be deleted.";
      if (!currentWorkspace().fresh && password !== db.password) throw "Wrong password.";
      db.workspaces = db.workspaces.filter((w) => w.id !== db.workspace);
      openWorkspace(db.workspaces[0].id);
    },
    // null: the picker was cancelled
    backup_pick: () => (db.backupFile === null ? null : (db.backupFile ?? "/Users/test/Backups/Clients 2026-11-20.blankey")),
    backup_create: ({ password }) => {
      if (password !== db.password) throw "Wrong password.";
      return db.backupTarget === null ? null : `/Users/test/Backups/${currentWorkspace().name} 2026-11-21.blankey`;
    },
    setup: ({ password }) => {
      delete currentWorkspace().fresh;
      db.initialized = true;
      db.unlocked = true;
      db.password = password;
      db.firstUse = "wizard";
      return "ABCD-EFGH-IJKL";
    },
    unlock: ({ password }) => {
      if (password !== db.password) throw "Wrong password or key";
      db.unlocked = true;
    },
    unlock_quick: () => false,
    unlock_recovery: () => {
      db.unlocked = true;
    },
    lock: () => {
      db.unlocked = false;
      emit("vault-locked");
    },
    touch: () => null,
    set_busy: () => null,
    copy_text: () => null,
    list_activity: ({ caseId } = {}) =>
      inCase(
        [
          ...db.requests.map((r) => ({ id: r.id, label: "Fill", details: "NZOK", outcome: "waiting", status: "pending", time: "2026-10-10T10:00", kind: r.kind, document_ids: [], fill_set_id: null, case_id: r.payload?.case_id ?? null })),
          ...db.activity,
        ],
        caseId
      ),
    list_fill_sets: ({ caseId } = {}) => inCase(db.sets, caseId),
    generate_fill_set: ({ id }) => generate(db.sets.find((s) => s.id === id)?.case_id),
    delete_fill_set: ({ id }) => {
      db.sets = db.sets.filter((s) => s.id !== id);
    },
    // newest first, as the vault lists them
    list_documents: ({ caseId } = {}) => inCase([...db.docs].sort((a, b) => b.id - a.id), caseId),
    list_collected_files: ({ caseId } = {}) =>
      (caseId == null ? db.collected : db.collected.filter((f) => f.case_id === caseId)).map((f) => ({ case_id: null, description: "", doctype: "", document: "", reading: false, ...f })),
    open_collected_files: () => null,
    export_collected_file: () => "/tmp/payslip.pdf",
    add_profile_files: ({ profileId }) => {
      const id = Math.max(0, ...db.collected.map((f) => f.id)) + 1;
      db.collected.unshift({ id, name: "id-card.jpg", type: "image/jpeg", size: 2048, profile_id: profileId, link_id: "", created_at: "2026-10-25T10:00:00", link_title: "", profile_name: null });
      return 1;
    },
    delete_collected_files: ({ ids }) => {
      db.collected = db.collected.filter((f) => !ids.includes(f.id));
    },
    list_links: () => db.links,
    create_link: ({ draft, requestId }) => {
      if (!draft.title.trim()) throw "Give the link a title";
      const link = { link_id: "Ab3dE9z", url: "https://relay.blankey.io/s/Ab3dE9z#qqj_9wO1CyKX9Pbh", title: draft.title };
      db.links.unshift({ ...link, case_id: draft.case_id ?? null, state: "open", submissions: 0, max_submissions: draft.max_submissions, fields: draft.fields.map((f) => f.label), expires_at: "2026-10-24T09:00:00Z" });
      if (requestId) removeRequest(requestId);
      return link;
    },
    delete_link: ({ linkId }) => {
      db.links = db.links.filter((l) => l.link_id !== linkId);
    },
    revoke_link: ({ linkId }) => {
      db.links.find((l) => l.link_id === linkId).state = "revoked";
    },
    list_submissions: ({ linkId }) => db.linkSubmissions.filter((s) => s.link_id === linkId),
    open_submission: ({ id, sid }) => {
      const found = sid ? db.submissions[sid] : Object.values(db.submissions).find((s) => s.request_id === id);
      if (!found) throw "This submission could not be opened, so it was dropped.";
      return found;
    },
    resolve_submission: ({ sid, values }) => {
      if (!values.name) return [{ key: "name", label: "Full name", message: "required" }];
      removeRequest(db.submissions[sid].request_id);
      return [];
    },
    discard_submission: ({ sid }) => {
      removeRequest(db.submissions[sid].request_id);
    },
    open_submission_file: () => null,
    export_submission_file: () => "/tmp/id-card.png",
    open_documents: () => null,
    document_preview: ({ id }) => {
      const { title, filename } = db.docs.find((d) => d.id === id);
      return { title, filename, preview: filename.endsWith(".pdf") ? pagesPreview : htmlPreview };
    },
    print_window: () => null,
    export_document: () => "/tmp/doc.pdf",
    delete_documents: ({ ids }) => {
      db.docs = db.docs.filter((d) => !ids.includes(d.id));
    },
    // without a case: global templates; with one: its own first, then the global ones
    list_templates: ({ caseId } = {}) => {
      const card = (tpl) => ({ ...tpl, local: tpl.case_id != null });
      const global = db.templates.filter((tpl) => tpl.case_id == null).map(card);
      return caseId == null ? global : [...db.templates.filter((tpl) => tpl.case_id === caseId).map(card), ...global];
    },
    make_template_global: ({ id }) => {
      delete db.templates.find((tpl) => tpl.id === id).case_id;
    },
    library_roots: () => db.roots,
    library_files: () => db.libraryFiles.filter((f) => db.roots.some((r) => r.id === f.root_id)),
    add_library_root: () => {
      db.roots.push({ id: 2, path: "/Users/test/Models", files: 0, added_at: "2026-10-20T09:00:00+00:00" });
      return { id: 2, report: { added: 0, updated: 0, moved: 0, missing: 0 } };
    },
    remove_library_root: ({ id }) => {
      db.roots = db.roots.filter((r) => r.id !== id);
    },
    rescan_library: () => null,
    show_library_file: () => null,
    open_library_file: () => null,
    library_preview: ({ id }) => (id === 5 ? pagesPreview : htmlPreview),
    pii_review: ({ source }) => review(db, source),
    pii_correct: ({ source, correction }) => {
      const state = piiState(db, source);
      const { action, texts = [], entities = [], start, end } = correction;
      const values = [...texts, ...entities.map((id) => [...detected, ...userHidden(state)].find((m) => m.id === id).value)];
      if (start !== undefined) values.push(reviewText.slice(start, end));
      for (const value of values) {
        if (action === "show") {
          state.hide = state.hide.filter((v) => v !== value);
          if (!state.show.includes(value)) state.show.push(value);
        } else if (action === "hide") {
          state.show = state.show.filter((v) => v !== value);
          state.ignore = state.ignore.filter((v) => v !== value);
          if (!detected.some((d) => d.value === value) && !state.hide.includes(value)) state.hide.push(value);
        } else if (action === "forget" || action === "remove") {
          const added = state.hide.includes(value);
          state.hide = state.hide.filter((v) => v !== value);
          state.show = state.show.filter((v) => v !== value);
          if (action === "remove" && !added) state.ignore.push(value);
        }
      }
      return review(db, source);
    },
    show_template_folder: () => null,
    delete_template: ({ id }) => {
      db.templates = db.templates.filter((t) => t.id !== id);
    },
    template_preview: ({ id }) =>
      delayed(db.previewDelay, {
        roles: { applicant: "person" },
        fields: { name: "{{ applicant.name }}", egn: "" },
        labels: { name: "Name" },
        examples: ["ex1"],
        blanks: 2,
        preview: id === "loan" ? htmlPreview : pagesPreview,
      }),
    list_profiles: () => db.profiles.filter((p) => p.global !== false),
    profile_fields: ({ id }) => db.fields[id],
    save_fields: ({ id, fields }) => {
      const problems = fields.filter((f) => f.key.includes(" ")).map((f) => ({ key: f.key, label: f.key, message: "use dotted words without spaces" }));
      if (!problems.length) db.fields[id] = fields;
      return problems;
    },
    // in a case: a local profile, linked to it
    create_profile: ({ name, kind, caseId = null, role = "" }) => {
      const id = Math.max(...db.profiles.map((p) => p.id)) + 1;
      db.profiles.push({ id, name, kind, global: caseId == null });
      db.fields[id] = [];
      if (caseId != null) {
        db.caseLinks.push({ case_id: caseId, profile_id: id, role });
        touch(caseId);
      }
      return id;
    },
    update_profile: ({ id, name, kind }) => Object.assign(db.profiles.find((p) => p.id === id), { name, kind }),
    delete_profile: ({ id }) => deleteProfile(id),
    make_profile_global: ({ id }) => {
      db.profiles.find((p) => p.id === id).global = true;
    },

    list_cases: () =>
      [...db.cases]
        .sort((a, b) => b.updated_at.localeCompare(a.updated_at))
        .map((c) => ({
          id: c.id,
          title: c.title,
          updated_at: c.updated_at,
          profiles: linksOf(c.id).map((l) => db.profiles.find((p) => p.id === l.profile_id).name),
          files: db.collected.filter((f) => f.case_id === c.id).length,
          sample: c.sample === true,
        })),
    create_case: ({ title }) => {
      if (!title.trim()) throw "Give the case a title";
      const id = nextId(db.cases);
      db.cases.push({ id, title: title.trim(), notes: "", created_at: now(), updated_at: now() });
      return id;
    },
    first_use_set: ({ stage }) => {
      db.firstUse = stage;
    },
    list_samples: () => SAMPLES.map(({ id, title, description }) => ({ id, title, description })),
    // an invented contract and the two people in it
    create_sample_case: ({ sample = SAMPLES[0].id } = {}) => {
      const source = SAMPLES.find((s) => s.id === sample);
      if (!source) throw `Unknown sample ${sample}`;
      const id = nextId(db.cases);
      db.cases.push({ id, title: source.title, notes: "", sample: true, sample_id: source.id, created_at: now(), updated_at: now() });
      for (const [name, role] of [["Maria Example", "lender"], ["Peter Sample", "borrower"]]) {
        const profile = nextId(db.profiles);
        db.profiles.push({ id: profile, name, kind: "person", global: false });
        db.fields[profile] = [{ key: "name", label: "Full name", type: "text", value: name }];
        db.caseLinks.push({ case_id: id, profile_id: profile, role });
      }
      db.collected.unshift({ id: nextId(db.collected), case_id: id, profile_id: null, link_id: "", name: "Loan contract.docx", type: "docx", size: 20 * 1024, description: "Sample loan contract", created_at: now(), link_title: "", profile_name: null });
      db.firstUse = null;
      return id;
    },
    sample_guide_hide: ({ caseId }) => {
      db.cases.find((c) => c.id === caseId).guide_hidden = true;
    },
    connect_claude_desktop: () => "claude_desktop_config.json",
    get_case: ({ id }) => {
      const found = db.cases.find((c) => c.id === id);
      if (!found) throw `Unknown case ${id}`;
      const profiles = linksOf(id).map((l) => {
        const p = db.profiles.find((x) => x.id === l.profile_id);
        const document = db.collected.find((f) => f.profile_id === p.id && f.doctype)?.document ?? "";
        return { id: p.id, name: p.name, kind: p.kind, global: p.global !== false, role: l.role, cases: casesOf(p.id).length, document };
      });
      const count = (rows) => rows.filter((r) => r.case_id === id).length;
      const counts = {
        files: count(db.collected),
        profiles: profiles.length,
        templates: count(db.templates),
        fill_sets: count(db.sets),
        documents: count(db.docs),
        activity: count(db.activity) + db.requests.filter((r) => r.payload?.case_id === id).length,
      };
      const { sample_id: _, guide_hidden: __, ...row } = found;
      return { ...row, sample: found.sample === true, guide: guideOf(found, counts), profiles, counts };
    },
    update_case: ({ id, title, notes }) => {
      const found = db.cases.find((c) => c.id === id);
      if (title != null) {
        if (!title.trim()) throw "Give the case a title";
        found.title = title.trim();
      }
      if (notes != null) found.notes = notes;
      touch(id);
    },
    delete_case: ({ id }) => {
      const only = linksOf(id)
        .map((l) => db.profiles.find((p) => p.id === l.profile_id))
        .filter((p) => p.global === false && casesOf(p.id).length === 1);
      const removed = (key, rows) => {
        const kept = rows.filter((r) => r.case_id !== id);
        const n = rows.length - kept.length;
        db[key] = kept;
        return n;
      };
      const deleted = {
        files: removed("collected", db.collected),
        fill_sets: removed("sets", db.sets),
        documents: removed("docs", db.docs),
        templates: removed("templates", db.templates),
        profiles_deleted: only.length,
        profiles_unlinked: linksOf(id).length - only.length,
      };
      only.forEach((p) => deleteProfile(p.id));
      db.caseLinks = db.caseLinks.filter((l) => l.case_id !== id);
      db.activity = db.activity.map((r) => (r.case_id === id ? { ...r, case_id: null } : r));
      db.cases = db.cases.filter((c) => c.id !== id);
      return deleted;
    },
    pick_files: () => db.pickPaths ?? ["/Users/test/Downloads/id-card.jpg", "/Users/test/Downloads/notary-deed.pdf", "/Users/test/Downloads/power-of-attorney.docx"],
    recognize_files: ({ paths }) => paths.map((path) => ({ path, type: fileType(path.split(/[\\/]/).pop()) })),
    import_case_files: ({ caseId, items }) => {
      const converted = [];
      for (const { path, description } of items) {
        let name = path.split(/[\\/]/).pop();
        // this computer converts old Word files, unless the test says it cannot
        if (/\.doc$/i.test(name) && db.convertsDoc !== false) {
          name = `${name}x`;
          converted.push(name);
        }
        db.collected.unshift({
          id: nextId(db.collected),
          case_id: caseId,
          profile_id: null,
          link_id: "",
          name,
          type: fileType(name),
          size: 200 * 1024,
          description,
          created_at: now(),
          link_title: "",
          profile_name: null,
        });
      }
      touch(caseId);
      if (db.reading) readImported(db.collected.slice(0, items.length));
      const names = items.map(({ path }) => path.split(/[\\/]/).pop());
      return { count: items.length, files: db.collected.slice(0, items.length).reverse(), converted, old_word: db.convertsDoc === false ? names.filter((name) => /\.doc$/i.test(name)) : [] };
    },
    update_case_file: ({ id, description, name }) => {
      const file = db.collected.find((f) => f.id === id);
      if (description != null) file.description = description;
      if (name != null) file.name = name;
    },
    read_case_file: ({ id }) => {
      if (db.reading) readImported([db.collected.find((f) => f.id === id)]);
    },
    check_document: ({ id }) => {
      const file = db.collected.find((f) => f.id === id);
      const held = db.fields[file.profile_id] || [];
      const reads = db.reads[id] || [];
      return {
        profile: { id: file.profile_id, name: file.profile_name },
        document: file.document,
        fields: reads.map(({ key, label, type = "text", read, status = "ok" }) => ({ key, label, type, value: held.find((f) => f.key === key)?.value ?? "", read, status })),
        preview: {
          type: "pages",
          names: reads.map((r) => r.key),
          pages: [{ image: PAGE_IMAGE, width: 856, height: 540, boxes: Object.fromEntries(reads.filter((r) => r.box).map((r) => [r.key, [r.box]])) }],
        },
      };
    },
    save_document_check: ({ id, values }) => {
      const file = db.collected.find((f) => f.id === id);
      const reads = db.reads[id] || [];
      const bad = reads.filter((r) => r.type === "egn" && values[r.key] && !/^\d{10}$/.test(values[r.key]));
      if (bad.length) return bad.map((r) => ({ key: r.key, label: r.label, message: "Invalid EGN" }));
      const held = (db.fields[file.profile_id] ||= []);
      for (const { key, label, type = "text" } of reads) {
        const found = held.find((f) => f.key === key);
        if (found) found.value = values[key] ?? "";
        else held.push({ key, label, type, value: values[key] ?? "" });
      }
      return [];
    },
    case_file_preview: ({ id }) => {
      const { type } = db.collected.find((f) => f.id === id);
      if (type.startsWith("image/")) return { type: "image", image: PAGE_IMAGE };
      return type === "application/pdf" ? pagesPreview : htmlPreview;
    },
    // profiles a case can add: global ones not in it, and local ones of other cases (named by their cases)
    linkable_profiles: ({ caseId }) =>
      db.profiles
        .filter((p) => !linksOf(caseId).some((l) => l.profile_id === p.id))
        .filter((p) => p.global !== false || casesOf(p.id).length)
        .map((p) => ({ id: p.id, name: p.name, kind: p.kind, global: p.global !== false, cases: casesOf(p.id).map((l) => caseTitle(l.case_id)) })),
    link_case_profile: ({ caseId, profileId, role }) => {
      const found = db.caseLinks.find((l) => l.case_id === caseId && l.profile_id === profileId);
      if (found) found.role = role;
      else db.caseLinks.push({ case_id: caseId, profile_id: profileId, role });
      touch(caseId);
    },
    // a local profile on its last case goes with it
    remove_case_profile: ({ caseId, profileId }) => {
      const p = db.profiles.find((x) => x.id === profileId);
      db.caseLinks = db.caseLinks.filter((l) => !(l.case_id === caseId && l.profile_id === profileId));
      touch(caseId);
      if (p.global !== false || casesOf(profileId).length) return false;
      deleteProfile(profileId);
      return true;
    },
    next_request: () => {
      if (!db.unlocked) throw "Vault is locked";
      const request = db.requests[0];
      return request ? { request, profile_name: "John", existing: { email: "old@example.com" } } : null;
    },
    cancel_request: ({ id }) => removeRequest(id),
    resolve_profile_input: ({ id, values }) => {
      if (!values.email) return [{ key: "email", label: "Email", message: "required" }];
      removeRequest(id);
      return [];
    },
    pick_request_file: () => {
      if (db.pickedFile === null) return null;
      const name = db.pickedFile || "form.pdf";
      return { path: `/Users/test/${name}`, name };
    },
    share_upload: ({ id }) => {
      removeRequest(id);
      return { outcome: "uploaded", file_id: "file:0f8fad5b-d9cb-469f-a165-70867728950e", kind: "pdf", size: 1024 };
    },
    share_library_request: ({ id }) => {
      removeRequest(id);
      return { outcome: "shared", file_id: "lib:4", kind: "docx", size: 2048 };
    },
    fill_open: ({ args }) => fillSession(db, args),
    fill_evaluate: ({ args }) => evaluate(args),
    fill_preview: () => ({ nzok: pagesPreview, loan: htmlPreview }),
    fill_profile_entries: ({ profileId }) => [{ path: "name", value: `profile ${profileId} name`, profile: profileId }],
    fill_save: ({ args }) => {
      if (!args.name) throw "Enter a fill set name";
      if (args.request_id) removeRequest(args.request_id);
      return { fill_set_id: 9, document_ids: args.generate ? generate(args.case_id) : [] };
    },
    fill_close: ({ args }) => removeRequest(args.request_id),
    catalog: ({ language }) => (language === "en" ? {} : JSON.parse(readFileSync(new URL(`../i18n/${language}.json`, import.meta.url), "utf8"))),
    focused: () => null,
    language_set: ({ language }) => {
      db.deviceLanguage = language;
    },
    log_error: () => null,
    telemetry_status: () => db.telemetry,
    telemetry_set: ({ enabled }) => {
      db.telemetry = enabled;
    },
    beta_data_status: () => db.betaData,
    beta_data_set: ({ enabled }) => {
      db.betaData = enabled;
    },
    beta_page_view: () => null,
    beta_replay_config: () => null,
    update_status: () => db.update,
    update_check: () => {
      db.update = { ...db.update, state: "ready", version: "0.3.0" };
      return db.update;
    },
    update_install: () => null,
    update_auto_set: ({ enabled }) => {
      db.update.auto = enabled;
    },
    relay_status: () => db.relay,
    relay_summary: () => ({
      signed_in: db.relay.signed_in,
      state: db.relay.state,
      account: db.relay.account,
      chat: db.relay.chat ?? false,
      credit_used: db.relay.credit_used ?? false,
    }),
    case_chat: ({ caseId }) => ({ messages: [], summary: null, ...db.chats[caseId], running: db.chatRunning.includes(caseId) }),
    // the turn's events are the test's to emit
    send_chat_message: () => {
      if (!db.relay.chat) throw "The assistant is not available";
      return `turn-${calls.filter(([cmd]) => cmd === "send_chat_message").length}`;
    },
    stop_chat: () => null,
    chat_running: () => db.chatRunning,
    doc_configs_status: () => db.docConfigs,
    refresh_doc_configs: () => {
      if (db.docConfigsRefused) throw db.docConfigsRefused;
      db.docConfigs = { ...(db.docConfigsNext ?? db.docConfigs), checked_at: now() };
      return db.docConfigs;
    },
    relay_login: () => {
      db.relay.state = "signing_in";
    },
    // the relay emails 123456, another code to the same address only a minute later; the app connects a moment
    // after the right code
    relay_email_start: ({ email }) => {
      if (!email.includes("@")) throw "Enter a valid email address.";
      if (email === db.emailTo && Date.now() - db.emailSentAt < 60_000) throw "Too many codes were asked for. Wait a minute and try again.";
      Object.assign(db, { emailCode: "123456", emailTo: email, emailSentAt: Date.now() });
    },
    relay_email_verify: ({ email, code }) => {
      if (code.replace(/\D/g, "") !== db.emailCode) throw "That code is not right. Check the email and try again.";
      Object.assign(db.relay, { signed_in: true, state: "connecting", account: email, chat: false });
      emit("relay-status");
      setTimeout(() => {
        Object.assign(db.relay, { state: "connected", chat: true });
        emit("relay-status");
      }, 300);
    },
    relay_open_terms: () => null,
    relay_logout: () => {
      Object.assign(db.relay, { signed_in: false, state: "signed_out", account: null });
      db.docConfigs = { state: "none", version: "", checked_at: null, documents: 0, skipped: 0 };
    },
    relay_revoke: ({ grantId }) => {
      db.relay.grants = db.relay.grants.filter((g) => g.grant_id !== grantId);
    },
    relay_set_url: ({ url }) => {
      const next = url ?? "https://relay.blankey.io";
      if (!next.startsWith("https://")) throw `${next} must use https://`;
      Object.assign(db.relay, { url: next, official: !url, signed_in: false, state: "signing_in", account: null, grants: [] });
    },
    relay_open_account: () => null,
  };

  const tauri = {
    core: {
      invoke: async (cmd, args = {}) => {
        calls.push([cmd, args]);
        const handler = handlers[cmd];
        if (!handler) throw new Error(`fake backend: no command ${cmd}`);
        return structuredClone(await handler(args));
      },
    },
    event: {
      listen: async (name, listener) => {
        (listeners[name] ||= []).push(listener);
      },
    },
  };
  const called = (cmd) => calls.filter(([c]) => c === cmd).map(([, args]) => args);
  return { db, calls, called, emit, tauri };
}

const now = () => new Date().toISOString().slice(0, 19);

const FILE_TYPES = { pdf: "application/pdf", docx: "application/vnd.openxmlformats-officedocument.wordprocessingml.document", png: "image/png", jpg: "image/jpeg", jpeg: "image/jpeg", heic: "image/heic" };
const fileType = (name) => (/\.doc$/i.test(name) ? "application/msword" : FILE_TYPES[name.split(".").pop().toLowerCase()] || "application/octet-stream");

const delayed = (ms, value) => (ms ? new Promise((resolve) => setTimeout(() => resolve(value), ms)) : value);

const count = (value) => reviewText.split(value).length - 1;
const userHidden = (state) => state.hide.map((value, i) => ({ id: `pii:${i + 2}`, value }));

function piiState(db, source) {
  db.pii ??= {};
  db.pii[source] ??= { hide: [], show: [], ignore: [] };
  return db.pii[source];
}

/** Marks every place of the members in the text, numbered per member, as the backend renders the preview. */
function reviewHtml(members) {
  const marks = [];
  for (const m of members) {
    const at = [];
    for (let i = reviewText.indexOf(m.value); i >= 0; i = reviewText.indexOf(m.value, i + 1)) at.push(i);
    at.forEach((start, n) => {
      if (marks.some((x) => x.start === start)) return;
      const attrs = m.id.startsWith("shown:") ? `class="pii shown" data-v="${m.id.slice(6)}"` : `class="pii" data-e="${m.id}"`;
      marks.push({ start, end: start + m.value.length, html: `<mark ${attrs} data-n="${n}">${m.value}</mark>` });
    });
  }
  marks.sort((a, b) => a.start - b.start);
  let html = "";
  let at = 0;
  for (const m of marks) {
    html += reviewText.slice(at, m.start) + m.html;
    at = m.end;
  }
  return `<p><span data-b="0" data-o="0">${html + reviewText.slice(at)}</span></p>`;
}

/** One row per value in document order, with its members, as the backend sends them. */
function review(db, source) {
  const state = piiState(db, source);
  const members = [
    ...detected.filter((d) => !state.show.includes(d.value) && !state.ignore.includes(d.value)).map((d) => ({ ...d, occurrences: count(d.value), hidden: true, user: false })),
    ...userHidden(state).map((m) => ({ ...m, occurrences: count(m.value), hidden: true, user: true })),
    ...state.show.map((value, i) => {
      const found = detected.find((d) => d.value === value);
      return { id: `shown:${i}`, value, occurrences: count(value), hidden: false, user: !found };
    }),
  ];
  const rows = new Map();
  for (const m of [...members].sort((a, b) => reviewText.indexOf(a.value) - reviewText.indexOf(b.value))) {
    const key = m.value.toLowerCase();
    rows.set(key, [...(rows.get(key) || []), m]);
  }
  const items = [...rows].map(([key, ms]) => ({
    key,
    value: ms[0].value,
    hidden: ms.some((m) => m.hidden),
    user: ms.some((m) => m.user),
    occurrences: ms.reduce((n, m) => n + m.occurrences, 0),
    ids: ms.map((m) => m.id),
    members: ms,
  }));
  return { preview: { type: "html", names: [], html: reviewHtml(members) }, items };
}
