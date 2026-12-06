# Blankey relay protocol (v1)

Blankey's MCP server only listens on 127.0.0.1. A relay lets web-based agents (claude.ai custom connectors and other
remote MCP clients) reach it: the agent talks OAuth 2.1 + streamable HTTP MCP to the relay, and the relay forwards each
MCP request over a WebSocket that the desktop app keeps open to it. The app never accepts inbound connections.

The official relay is run by the Blankey project.

```
agent --OAuth 2.1 + DCR--> relay (authorization server, MCP resource)
agent --POST /mcp (Bearer)--> relay --WebSocket frame--> Blankey app --> local MCP server (in process)
```

## Trust model

- The relay sees MCP traffic: profile and field metadata, templates, example data and request status. Blankey's tools
  never return vault values (see `mcp::tools::tests::no_tool_leaks_vault_values`), so real personal data does not pass
  through it.
- The device has the final say. An agent only gets tokens after the user accepts it in the app (`approve` frame), and
  each of the user's computers asks before it serves an agent for the first time.
- The app keeps its own allowlist of accepted grants and answers 403 to MCP frames for any other grant, so a relay
  cannot attach an agent without the user.
- Remote sessions cannot read local files by path; agents get files through `request_file`, which the user answers
  with a file picker; the agent gets a file id and size, never the file name. Each agent (grant) only sees its own
  requests and files. Long waits are capped (`wait_request` ≤ 50 s per call over a relay).
- Collection links: the relay stores one sealed blob per submission and never sees its plaintext or the key
  fingerprint in the link's fragment (see Collection links below).
- Case chat: a relay that offers it runs the agent, so it sees the conversation and the same tool metadata an agent
  sees, as claude.ai does. It reaches the app's tools only under a `case:` grant that the app accepts while its own
  turn for that case runs. The official relay logs and stores nothing of the content, and sends model calls through
  Cloudflare AI Gateway, with prompt logging off, to Workers AI models (see Case chat below).

## Discovery

`GET {relay}/.well-known/blankey-relay` → `200 application/json`

```json
{
  "protocol": 1,
  "issuer": "https://relay.example.com",
  "device_register": "https://relay.example.com/device/register",
  "device_connect": "wss://relay.example.com/device/connect",
  "device_revoke": "https://relay.example.com/device/grants/revoke",
  "mcp_url": "https://relay.example.com/mcp",
  "account_url": "https://relay.example.com/account",
  "device_resource": "https://relay.example.com/device",
  "device_links": "https://relay.example.com/device/links",
  "device_inbox": "https://relay.example.com/device/inbox",
  "device_profile": "https://relay.example.com/device/profile",
  "device_doc_configs": "https://relay.example.com/device/doc-configs",
  "chat_url": "https://relay.example.com/device/chat",
  "email_start": "https://relay.example.com/auth/app/email",
  "email_verify": "https://relay.example.com/auth/app/code",
  "terms_url": "https://relay.example.com/terms",
  "privacy_url": "https://relay.example.com/privacy"
}
```

`device_resource` is optional: the OAuth resource the app's tokens are for (see below). Relays with a single resource
for everything leave it out. `device_links` and `device_inbox` are optional too: relays without collection links
leave them out, and older apps ignore them. `device_profile` is optional as well (see Profile below), and so is
`chat_url` (see Case chat below): an app that finds none shows "This relay offers no assistant". `device_doc_configs`
is optional too (see Document config sets below): without it the app reads no file as a known document.
`email_start` and `email_verify` are optional (see Email code below): without them the app signs in through the
browser only. `terms_url` and `privacy_url` are optional too: the pages a new account agrees to, which the app opens
in the browser from its sign-up step.

The app refuses a relay whose `protocol` it does not support, and any URL that is not `https`/`wss` unless the host is
`localhost` or `127.0.0.1` (for development). `account_url` is shown to the user (sign up, billing, devices).

## OAuth

The relay is an OAuth 2.1 authorization server:

- RFC 8414 metadata at `{issuer}/.well-known/oauth-authorization-server`
- Two protected resources (RFC 8707, RFC 9728): `mcp_url` for agents, as MCP clients name the MCP URL in `resource`,
  and `device_resource` for the device endpoints. Each publishes its metadata at
  `{issuer}/.well-known/oauth-protected-resource/<path>` (`/mcp`, `/device`); `401` responses carry
  `WWW-Authenticate: Bearer resource_metadata="<that url>"`. A token is bound to one resource and refused (`401`) on
  the other. An agent's authorization request without `resource` gets `mcp_url`; a `scope=device` request without
  one gets `device_resource`, so apps that do not send it keep working. A relay without `device_resource` has one
  resource, its origin, for both
- RFC 7591 dynamic client registration; public clients (`token_endpoint_auth_method: none`)
- Authorization code with PKCE (`S256` only), refresh tokens with rotation

Two scopes:

| Scope | Client | Used for |
|---|---|---|
| `device` | the Blankey app | `device_register`, `device_connect`, `device_revoke` |
| `mcp` | agents | `mcp_url` |

A client asks for one scope at a time. Relays should only grant `device` to clients whose redirect URI is a
loopback address, so a web agent cannot obtain a device token.

### Desktop app

1. Registers itself (DCR) with `client_name: "Blankey"` and the redirect URI
   `http://127.0.0.1:{port}/relay/callback`, where `{port}` is the app's local MCP port. It registers again when the
   port changes. Relays should also accept any port on a loopback redirect (RFC 8252 §7.3).
2. Opens the system browser on the authorization endpoint with `scope=device`, `resource=<device_resource>` (when the
   relay names one), PKCE and `state`; the user signs in on
   the relay.
3. Exchanges the code; keeps the refresh token in the OS keychain.
4. `POST device_register` with `Authorization: Bearer <device token>` and `{"name": "<host name>", "platform":
   "macos|windows|linux"}` → `200 {"device_id": "<id>", "account": "<email>"}`. The id is stable; the app stores it and
   sends it again on later registrations (`{"device_id": ...}`) to keep the same device. `account` is optional: the
   signed-in account as the user knows it, shown in the app.

#### Email code

Instead of steps 2 and 3, a relay that names `email_start` and `email_verify` lets the app sign the user in without
the browser: the user types an email address in the app, and then the code the relay emails to it. Both requests are
JSON POSTs without a token, with `Accept-Language` set to the app's UI language. The relay writes the email in it,
and an account without a language, such as a new one, takes it as its language.

- `POST email_start {"email": "<address>"}` → `204`; the relay emails a 6-digit code to the address, creating no
  account yet.
- `POST email_verify {"email", "code", "client_id", "redirect_uri", "code_challenge", "code_challenge_method":
  "S256"}`, with the app's registered client and a fresh PKCE challenge → `200 {"code": "<authorization code>"}`. The
  relay signs in to the account, or creates it, and issues the same `scope=device` grant as the authorization
  endpoint. The app exchanges the code at the token endpoint with its verifier, as in step 3, then goes on with
  step 4.

Errors are JSON `{"error", "error_description"}`:

| Status | `error` | Meaning |
|---|---|---|
| 400 | `invalid_email` | Not an email address |
| 429 | `too_many` | Too many codes for this address or from this network, or too many wrong codes for this address today; `retry_after` is in seconds (the app treats more than two minutes as the daily cap) |
| 400 | `invalid_client` | Unknown client, a redirect URI that is not a registered loopback one, or no S256 challenge; the code is not spent, and the app registers again |
| 400 | `code_wrong` | Not the code that was sent |
| 400 | `code_expired` | The code is too old, used, or was guessed wrong too often; the user asks for a new one |
| 403 | `blocked` | The account is blocked |

### Agents

The agent registers (DCR) and starts authorization with `scope=mcp`. The relay:

1. signs the user in;
2. may refuse with an explanation page (no subscription etc.);
3. creates a grant id and sends `approve` to the primary device (see below); when no device is online, or it does not
   answer within 120 s, the authorization fails with `access_denied`;
4. on `accepted: true` issues the code. All tokens from this consent are tied to the grant id, which belongs to the
   account, not to one device. A new authorization by the same client may replace that client's earlier grant.

### Primary device

Only one device per account receives agent requests: the primary one. The app claims it when the user unlocks
Blankey (`primary` frame below); the primary device is the connected one that claimed it last, or, when none of the
connected devices has, the one seen most recently. Other devices stay connected and take over when the primary one
goes offline.

The first time a grant reaches a device that has not answered for it, the relay sends that device an `approve` frame
for the existing grant and forwards the request only once it is accepted. The relay remembers each device's answer;
requests that arrive while the question is open wait for the same answer. A device that refused gets `403` with a
JSON-RPC error for that grant from then on.

## Device WebSocket

`GET device_connect?device_id=<id>` with `Authorization: Bearer <device token>`, upgraded to a WebSocket.
`401` means refresh the token; `402` means the account needs attention (the app shows `account_url`); `404` means the
device is unknown (register again). One connection per device: a new one replaces the old one.

Every frame is a JSON text message with `"v": 1` and a `type`. Unknown types are ignored. `id` is a string chosen by
the sender of the request and echoed in the reply.

### Keep-alive

The app sends `{"v":1,"type":"ping"}` every 30 s; the relay replies `{"v":1,"type":"pong"}`. The app reconnects after
a missed pong or a close, with exponential backoff from 1 s to 60 s plus jitter.

### MCP

Relay → app, for each HTTP request the agent sends to `mcp_url`:

```json
{"v": 1, "type": "mcp", "id": "r-17", "grant": "g-abc", "client_name": "Claude",
 "method": "POST", "headers": {"content-type": "application/json", "accept": "application/json, text/event-stream",
 "mcp-session-id": "…", "mcp-protocol-version": "2025-06-18"}, "body": "<JSON-RPC text>"}
```

Forward `content-type`, `accept`, `last-event-id` and every `mcp-*` header (`mcp-session-id`, `mcp-protocol-version`,
and the `mcp-method`, `mcp-name` and `mcp-param-*` that MCP 2026-07-28 requires); drop all others. The app forwards the
same set to its MCP server. `method` is `POST`, `GET` or `DELETE`.

App → relay:

```json
{"v": 1, "type": "mcp_result", "id": "r-17", "status": 200,
 "headers": {"content-type": "application/json", "mcp-session-id": "…"}, "body": "<JSON-RPC text>"}
```

The relay returns `status`, `headers` and `body` to the agent as the HTTP response. The app's server runs in JSON
response mode, so bodies are complete JSON, not streams. If the grant is not on the app's allowlist the app answers
`status: 403`. If the device is not connected the relay answers the agent `503` with a JSON-RPC error
(`{"jsonrpc":"2.0","id":<request id or null>,"error":{"code":-32000,"message":"Blankey is not running on your computer"}}`).
The relay waits at least 60 s for an `mcp_result` and then answers `504` with a JSON-RPC error.

### Primary

App → relay when the user unlocks Blankey: `{"v": 1, "type": "primary", "id": "p-1"}`; the relay makes this device
the primary one and echoes the frame back. When the app is not connected at the time, it sends the claim after
connecting, and keeps sending it on each new connection until the relay has echoed it. A reconnect alone does not
claim.

### Approval

Relay → app during agent authorization, and when a grant first reaches a device that has not answered for it:

```json
{"v": 1, "type": "approve", "id": "a-3", "grant": "g-abc", "client_name": "Claude",
 "redirect_host": "claude.ai"}
```

App → relay: `{"v": 1, "type": "approval", "id": "a-3", "accepted": true}`. The app asks the user (and Touch ID
where available) and adds the grant to its allowlist only when accepted.

### Grants

App → relay: `{"v": 1, "type": "grants", "id": "q-1"}`; relay → app:
`{"v": 1, "type": "grants", "id": "q-1", "grants": [{"grant": "g-abc", "client_name": "Claude",
"created_at": "2026-10-12T10:00:00Z"}]}`: the grants this device accepted that the relay still honours. The app shows
them on the Connections page.

### Reports

App → relay, after each connect and every hour while connected: what the app did on this computer, as monthly
numbers from its local audit log.

```json
{"v": 1, "type": "report", "id": "u-1", "app": "0.2.2",
 "months": {"2026-10": {"doc_generated": 5, "template_saved": 1, "fill_set_saved": 2, "profile_created": 0},
            "2026-09": {"doc_generated": 12, "template_saved": 0, "fill_set_saved": 0, "profile_created": 0}}}
```

`months` holds absolute counts per month (`YYYY-MM`, UTC) for the current month and the three before it: documents
generated from templates, templates saved, fill sets saved, profiles created. The relay sets the device's numbers to
these values, never adds, so a repeated report changes nothing; it drops months outside that window and kinds it does
not know. Nothing about the documents themselves is sent. Relay → app: `{"v": 1, "type": "report", "id": "u-1",
"ok": true}`, or `"ok": false` with an `error` such as `invalid`. The socket already names the device, so a report is
only ever applied to the device that sent it. A relay without reports ignores the frame like any unknown type.

## Collection links

A collection link is a public form on the relay that someone else fills in for the user. The browser seals the
answers and files to an X25519 key that only the device that made the link holds; the relay passes on one opaque blob.

Device endpoints (device token; every call names the device with `?device_id=<id>`):

- `POST device_links {public_key, spec, expires_at, max_submissions}` → `201 {id, url}`; `402` when the account needs
  attention. `public_key` is the raw X25519 key, base64url. `url` is `<relay>/s/<id>`; the app appends
  `#<fingerprint>`, with `fingerprint = base64url(SHA-256(public_key)[..12])` (16 characters).
- `GET device_links` → `{links: [{id, url, state, submissions, max_submissions, created_at, expires_at,
  revoked_at}]}`, `state` being `open`, `expired`, `revoked` or `full`.
- `DELETE device_links/<id>` → `204`: revokes the link and deletes whatever is waiting for it. The app marks the link
  revoked first and drops anything it pulls for it afterwards; submissions it already received still open.
- `GET device_inbox` → `{inbox: [{sid, link_id, size, url}]}`: complete submissions; `url` is a presigned GET (no
  bearer token) valid for 10 minutes.
- `DELETE device_inbox/<sid>` → `204`. The app calls it once the blob is on disk, and only then creates the request.

Relay → app when a submission completes, with no reply: `{"v": 1, "type": "inbox", "id": "<sid>"}`. Delivery goes to
the device that made the link, not to the primary one. The app also drains `device_inbox` after each connect, so
submissions that arrive while it is offline still land.

The spec, public and served to anyone with the link:
`{title, from, note, fields: [{key, label, type, hint, required}], files: {max_files, kinds}}`. It holds no values and
no profile. `type` is one of the app's field types; `max_files` is 0 to 10; `kinds` are HTML `accept` tokens (`.pdf`,
`image/*`), empty for any file.

Wire format: `crypto::seal` (`ephemeral_pub(32) || nonce(12) || AES-256-GCM ciphertext`, key from X25519 and
HKDF-SHA256 with an empty salt and info `"blankey:seal" || ephemeral_pub || recipient_pub`) under AAD `link:<id>`. The
plaintext is `u32 BE header length || header JSON || file bytes back to back`, the header being
`{"v":1,"values":{"<key>":"…"},"files":[{"name","type","size"}],"submitted_at"}`. Files are up to 50 MB each and the
blob up to `max_files × 50 MB + 1 MB`. `src-tauri/tests/data/seal_vectors.json` holds vectors (seal and fingerprint)
that a browser implementation must reproduce; a Rust test keeps them current.

The form page is one static HTML file for every link, with its scripts under SRI and a strict CSP. Its script checks
the served public key against the fragment and refuses to seal on a mismatch or a missing fragment. The relay could
still serve a page that skips that check; monitoring the served page from the app and serving it from a separate
static origin are the documented next steps.

## Profile

`GET device_profile?device_id=<id>` with the device token → `200 {"lang": "bg" | null, "chat": true | false,
"credit_used": true | false, ...}`: `chat` says whether the case chat is on for this account (a relay may turn it on
per account; missing means false). `credit_used` says that the chat is off because the account has spent the
sign-up credit a relay may give each new account, and the chat is not turned on otherwise; the app then says how to
ask for more instead of offering the chat (missing means false).
`lang` is the UI language the
user chose for the account (the codes in the app's `ui/i18n/languages.json`, such as `en` and `bg`). The app shows
its window, tray and notifications in that language, or in the computer's language when it is null or unknown; MCP
output stays English. The app reads the profile after each connect, when its window gains focus, and on
`{"v": 1, "type": "profile"}` from the relay (no reply). Relays without `device_profile` leave the app to the
computer's language.

## Document config sets

The app can read a case file (a photo or scan of an ID card, a registration certificate) into a profile, on the
computer. Its engine knows no document: which documents there are, how a page is told to be one, where its fields are
and how the reading runs come in a **document config set**, which the app pulls from its relay. The request carries
nothing about the user's files.

`GET device_doc_configs?device_id=<id>&engine=<n>` with the device token, and `If-None-Match: "<version>"` when the
app holds a set. `engine` is the version of the app's engine.

| Answer | Meaning | The app |
|---|---|---|
| `200 {"engine": n, "version": "...", "files": {"<path>": "<text>", ...}}` with `ETag: "<version>"` | the current set | keeps it, replacing the one it held |
| `304` | the set it holds is the current one | goes on using it |
| `204` | no set this engine can run | drops the set it holds |
| `402` | the account may not have sets | drops the set it holds |

The set's files are opaque to this protocol: the app's engine parses them (`src-tauri/doctypes/src/set.rs`), leaves
out what it cannot run and refuses a set it cannot parse, keeping the one it held. The app asks after each connect,
every 30 minutes while connected, and when the user asks in Settings. A set is used for 24 hours after the relay last
answered `200` or `304`; after that, and after signing out, the app reads no file as a document until it has one
again. Profiles made earlier stay.

## Case chat

The case chat's agent runs on the relay; the app is the tool host and keeps every rule. The app posts one turn at a
time and reads the turn as server-sent events; the tool calls the agent makes come back to the app as `mcp` frames on
the device WebSocket, under the grant `case:<case uuid>`.

`POST chat_url?device_id=<id>` with the device token:

```json
{"turn_id": "<uuid>", "case": "<case uuid>", "context": "<case block>", "summary": "<text>" | null,
 "messages": [ModelMessage, ...], "user": [part, ...]}
```

- `messages`: the case's thread after its summary, as the app stored it from earlier `done` events. They are AI SDK
  `ModelMessage`s (roles `user`, `assistant`, `tool`; parts `text`, `file`, `reasoning`, `tool-call`, `tool-result`),
  stored and sent back verbatim.
- `user`: the new message's parts, `{"type": "text", "text"}` or `{"type": "file", "data", "mediaType"}`. A file's
  `data` is a `blankey://` URI, which the relay reads with `resources/read` before the model sees it, or inline
  base64 for an image. An attachment can also be a text part naming its handle, such as
  `[attached casefile:56 "lease.docx", docx, 48 KB]`.
- `context`: the case block (title, parties with roles and keys, files, notes; no values). The relay adds it to the new
  message; it is not part of the thread.
- `summary`: the summary from an earlier compaction, or null.

Before the stream, the relay may answer with JSON `{"error", "error_description"}`:

| Status | `error` | Meaning |
|---|---|---|
| 400 | `invalid_request` | The body is not a turn, or is too large |
| 402 | `account_needs_attention` | As for the device socket |
| 403 | `chat_not_enabled` | The account does not have the case chat |
| 403 | `chat_credit_used` | The account's sign-up credit is spent, and the chat is not turned on otherwise |
| 404 | `unknown_device` | The device is not this account's |
| 409 | `turn_exists` | This `turn_id` was already started |
| 429 | `chat_budget` | The month's budget is used up; `resets_at` says when it starts over |
| 503 | `device_offline` | The relay holds no socket for this device |

Otherwise `200 text/event-stream`, with these events (`event:` name, `data:` JSON) and `: ping` comments every 20 s:

- `thinking {text}`: a short summary, made by the relay, of what the model is thinking now: one line of at most about
  12 words, in the user's language. Each replaces the previous one as the live line; a step can have several, a few
  seconds apart, and one can come after the step's text has started. The raw reasoning never leaves the relay.
- `text_delta {text}`: the model's answer as it streams.
- `tool_call {id, name, input}` and `tool_done {id, is_error}`: one pair per tool call, for the tool cards.
- `status {state}`: `thinking` when the model starts thinking in a step, `compacting` while earlier turns are folded
  into the summary, `waiting` while a request waits for the user (the relay polls `wait_request` itself, in calls of at
  most 40 s), `retrying` when the model failed or sent nothing in a step and the relay runs that step again: the app
  drops the `text_delta`s of the failed step. A step whose tools already ran is never run again.
- `done {messages, stopped, error?, compaction?, model, usage}`, always last:
  - `messages`: the assistant and tool messages the turn added, in order, to append to the thread. Never the user
    message, which the app stores itself, and never a tool call without its result. A `reasoning` part holds its
    step's `thinking` summaries, one per line, not the raw reasoning.
  - `stopped`: `null` when the model finished; `step_limit`, `cancelled` or `error` otherwise. The messages are kept
    in every case, since their tools already ran.
  - `error {code, message}`: `device_offline`, `not_allowed` (the app refused the grant), `model_unavailable` (the
    model's provider failed, also after the relay's retries), `model_timeout` (the model sent nothing in time) or
    `internal`. `message` can be shown to the user.
  - `compaction {summary, folded}`: a new summary that covers the first `folded` of the sent `messages`; the app stores
    it and sends it as `summary`, with only the later messages, from the next turn on.
  - `model`: the model that served the last step, for debugging; `usage {input_tokens, cached_input_tokens,
    output_tokens}`.

A stream that ends without `done` (a relay deploy, a dropped connection) is a failed turn; the app keeps nothing of it.
`DELETE chat_url/<turn_id>?device_id=<id>` → `204` stops a turn (Stop, or the vault locking); its stream still ends with
`done`.

During the turn the relay sends `mcp` frames as in MCP above, with `grant: "case:<case uuid>"` and `client_name:
"Blankey assistant"`, to the device that posted the turn rather than the primary. The app answers them only while its
own turn for that case is running, under the same rules as any remote grant. Besides `tools/call`, the relay sends
`resources/read` for the `blankey://` URIs it finds in the new message and in `resource_link`s of tool results; what
each URI returns (an image, text, or an error) is the app's decision. Images reach the model; other binary content
does not.

## Revoking

`POST device_revoke` with the device token and `{"grant": "g-abc"}` → `204`. The relay must stop accepting tokens of
that grant immediately, on every device of the account. The app removes the grant from its allowlist first, so it is
refused even if this call fails.

## Anonymous metrics

Separate from the account's relay: every install posts to the official relay, signed in or not, a minute after launch
and then every hour, unless the user turns it off on the Connections page.

`POST https://relay.blankey.io/telemetry` with `X-Blankey-Telemetry: <key>` and a JSON body:

```json
{"v": 1, "id": "i-3f9c…", "app": "0.2.2", "platform": "macos", "online": false, "profiles": 3, "templates": 7,
 "months": {"2026-10": {"doc_generated": 5, "template_saved": 1, "fill_set_saved": 2, "profile_created": 0}, "…": {}},
 "opt_out": false}
```

`id` is a random id the install made for itself (`config.toml`), unrelated to any account or relay device id. `online`
says whether the install is signed in to Blankey Online. `months` has the shape and meaning of the `report` frame.
The key is the same for every build of a release (`BLANKEY_TELEMETRY_KEY` at build time); it keeps casual posts out,
nothing more. Turning the statistics off sends one last post with `"opt_out": true` and then nothing until they are
turned on again. Replies: `204`; `401` wrong key; `400` invalid body; `404` when the relay has metrics off. Nothing
about documents, profiles or templates themselves is ever sent.
