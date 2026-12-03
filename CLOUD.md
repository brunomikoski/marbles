# Cloud bridge

How services in the cloud (claude.ai, Claude Duet, ChatGPT, Grok, Claude Code cloud sessions, CI, Zapier) show islands on the user's PC and get answers back. Status on 2026-12-03: parked by the founder. Marbles is a local app that only needs to react while it runs, and a server relay works against that. Nothing here is built. The plan and the findings below stay for when a real need comes back, and every proposal still waits for the founder's yes.

## Why the inbox is not enough

- The inbox listens on `127.0.0.1:47821` and refuses any `Host` or `Origin` that is not this PC. That stays: it is what stops a web page from answering a Claude Code permission prompt.
- claude.ai, Claude Duet and ChatGPT reach tools only through remote MCP servers ("custom connectors"), and they call them from their own servers, not from the user's browser or PC. They can never reach the inbox.
- Claude Code cloud sessions run in a sandbox whose network allows listed domains only ("Trusted" by default). A hook there can reach our server only after the user adds its domain under the environment's Custom network access.

So the cloud needs a public address that is ours, and a path from there to the PC that opens no port on the PC.

## Shape

```
claude.ai / Duet / ChatGPT ──MCP──┐
CI / Zapier / cloud hooks ──HTTPS─┼──▶ Marbles server ──▶ the socket the dock opened ──▶ dock: same checks as the inbox ──▶ island
                                  │         ▲                                              │
                                  └─ answer ┴──────────────── button click ◀───────────────┘
```

## Proposals at a glance

| Area | Proposal | Why |
|---|---|---|
| One body | The island JSON from `GUIDELINES.md`, "Build an island", is the body for the MCP tools, the webhook and the local inbox alike. | One schema, one set of docs, one validator. A script moves from local to cloud by changing the address and adding a token. |
| Who checks | The server checks a body to refuse early with the inbox's own error words; the dock checks it again before it draws. | The dock enforces the rules, not the integrations, and not our server either. |
| Path to the PC | While signed in, the dock keeps one outbound WebSocket to the server. The server pushes down it. Entitlement renewal rides the same socket. | No open port, no tunnel, no polling on the PC. |
| Two doors | A remote MCP server for AI clients, and a plain HTTPS webhook for everything else. Both feed the same relay. | AI chat clients speak only MCP; CI and Zapier speak only HTTP. |
| Sign-in | MCP: OAuth with the Marbles account, which is what claude.ai and ChatGPT expect. Webhook: one token per connection, made and revoked in Marbles Settings. The PC: the device credential from sign-in. | Each door uses what its callers already support. |
| Fence | Cloud islands live under `cloud/<connection>/<id>`, so they cannot replace `claude` or `clocks`. Their card header names the source ("via claude.ai"). A cloud caller can never read other islands, press, or answer a local prompt. | A leaked token or a breached server can show islands, and nothing more. |
| Offline | The server keeps only the latest body per island, at most 24 hours. On reconnect the dock gets one snapshot. No history, no logged bodies. | Each post already replaces the whole state, so the latest is all that matters. Matches "Data" in `GUIDELINES.md`. |
| Several PCs | A post reaches every PC on the account, or only one profile when the caller names it. The first answer wins; the others clear. | Matches the local rule that whichever answers first wins. |
| Paid | Needs a valid entitlement, like the other cloud features in `DISTRIBUTION.md`. The local inbox stays open in every tier. | The server is the lock. |

## What it is for

1. A claude.ai chat, on the PC or the phone: "put a 25-minute focus timer on my dock", "pin today's three tasks".
2. Claude Duet finishes a background job or needs a decision: an amber island on the PC instead of only a phone notification.
3. A Claude Code cloud routine runs overnight: done or failed is on the dock in the morning.
4. A deploy in CI waits for approval: amber island with Approve and Reject; the click goes back to the pipeline.
5. Shop sales from a store webhook through Zapier, as a calm widget.

## MCP tools (draft)

| Tool | What it does |
|---|---|
| `show_island(id, body)` | Creates or replaces one of this connection's islands. Refusals come back in the inbox's words. |
| `clear_island(id)` | Removes it. |
| `list_islands()` | This connection's own islands only. |
| `ask(id, key, question, answers)` | Puts an Attention row with one button per answer on the island. Returns an `ask_id` at once. |
| `get_answer(ask_id, wait)` | Waits up to `wait` seconds (at most 50) and returns the answer, or "pending". |
| `island_rules` (resource) | `GUIDELINES.md`, "Build an island", so a chat model can build a valid body without guessing. |

`ask` and `get_answer` are two tools because a click can take hours and the clients cut off long tool calls. A chat asks and checks back later in the turn; a cloud agent such as Duet or a routine checks back on its next step.

## Webhook (draft)

The same routes as the local inbox, under the server's address, with `Authorization: Bearer <token>`:

- `POST /island/<id>` with the island body.
- `POST /island/<id>/clear`.
- `POST /ask` returns `{"ask_id": ...}`; `GET /ask/<ask_id>?wait=30` waits for the answer.

No callback URLs in the first version: calling out to any address a caller names turns our server into a proxy for theirs. Callers wait on `GET /ask` instead.

For services that only take a URL (IFTTT, some webhooks), the token may go in the path instead of the header.

## Who connects how

| Source | Door | What the user does |
|---|---|---|
| claude.ai, Claude mobile, Cowork, Claude Duet | MCP | Customize > Connectors > Add custom connector, paste the Marbles URL, sign in. Whether Duet calls custom connectors during its background runs is untested. |
| ChatGPT | MCP | Turn on developer mode, add the connector URL, sign in. |
| Claude Code cloud sessions and routines | Webhook from the same hooks we install locally, or the MCP connector | Hooks: the token as an environment secret, and our domain under the environment's Custom network access. |
| CI (GitHub Actions), Zapier, Make, scripts | Webhook | Copy the URL and token from Marbles Settings. |
| Claude Code CLI, Codex CLI, local scripts | The local inbox, unchanged | Nothing. |

`PRODUCT.md` chose the CLI and inbox over an MCP server on 2026-12-01. That still holds on the PC. Cloud clients cannot run a command on the PC, so for them MCP is the only door there is.

## Threats

| Threat | Defence |
|---|---|
| A leaked token posts fake islands, such as an amber row saying "Claude needs you" that links to a phishing page | One token per connection, revoked in one click. The card names the source. Cloud ids cannot take a built-in island's place. `open` takes only `https://` links. |
| A cloud caller answers a local Claude Code permission | Not possible by design: the socket carries cloud-island messages only, and the dock never maps them to `/dock/press` or to a local item. |
| Our server is breached | It can show islands on every dock, and nothing else: the dock runs the same checks and the same fence. |
| A flood of posts | The server merges posts faster than once a second per island, caps 16 cloud islands per account and the body size, and refuses past the cap with the reason. |
| Island text sits on our server | Only the latest body, at most 24 hours. Logs name the connection and island id, never the body. End-to-end encryption per connection is possible later, at the cost of the server's early checks. |

## Pillar check

- **UX first:** connecting is a URL and a sign-in in the client the user already uses. Marbles Settings lists every connection in plain words, with when it last posted and a Remove button.
- **Eye candy:** cloud islands are ordinary islands, with the same parts, tones and springs. The only new pieces to design are the source label and the connections list.
- **Expandable:** this is the pillar it serves. Any cloud AI client builds an island from `GUIDELINES.md`, with no core change.
- **Blazing fast:** one idle socket, and the server pushes. The dock reconnects when Windows reports the network is back, not on a timer, with a backoff only for server errors. Cost: the first connection the dock keeps open all the time.

## Work in the dock, needed either way

1. Answer buttons for pushed islands. `GUIDELINES.md` says they are "not open to pushed islands yet"; `ask` needs them, and local pushed islands gain them too. No backend needed.
2. The source label in the card header of a cloud island.
3. The connections list in Marbles Settings.
4. The socket client: sign-in credential, snapshot on reconnect, network-change events.

## Order of work (ballpark, after sign-in exists)

1. Answer buttons for pushed islands, local only. 1 to 2 days. Can start now.
2. Server: device socket, relay, latest-body store. About 3 days.
3. Webhook door, tokens, connections list. 2 to 3 days.
4. MCP door with OAuth. 3 to 5 days, most of it OAuth.
5. `ask` round trip end to end, with first-answer-wins across PCs. About 2 days.
6. Try it from claude.ai, Duet, ChatGPT and a Claude Code cloud routine. About 1 day.

About 2.5 weeks on top of accounts.

## Findings, 2026-12-03

Researched right before the bridge was parked, so a later attempt starts here.

### MCP is the shared door

claude.ai, Claude Duet, ChatGPT and Grok all reach outside tools the same way: a remote MCP server at a public URL, with OAuth sign-in. One server serves them all, with no code per app. A bot that speaks no MCP (Telegram, Discord, CI) uses the webhook.

| App | What it supports | Source |
|---|---|---|
| claude.ai, Claude mobile, Cowork | Custom connectors with OAuth. Claude uses a Client ID Metadata Document (CIMD) when the authorization server advertises it, and falls back to Dynamic Client Registration (DCR) otherwise. The `resource` in the protected-resource metadata must match the URL the user pastes exactly, path included. Redirect: `https://claude.ai/api/mcp/auth_callback`. User reports show connections failing at Connect even after registration succeeds, so test early. | [Claude docs](https://www.claude.com/docs/connectors/building/authentication), [user reports](https://github.com/anthropics/claude-ai-mcp/issues) |
| Claude Duet | Research preview since October 2026. It uses the connectors already set up in Claude. Nothing official says whether that includes custom connectors. | [Help article](https://support.claude.com/en/articles/17631495-get-started-with-claude-duet) |
| Grok | The xAI API takes remote MCP servers as tools (official). Custom connectors in the Grok app are reported only by third-party sites. | [xAI docs](https://docs.grok.com/developers/tools/remote-mcp), [third party](https://skillsplayground.com/integrations/grok/) |
| ChatGPT | Developer mode takes a connector URL, as under "Who connects how". Not rechecked. | |

### Endpoints

All on the existing Worker, beside `/v1/session` and `/v1/pass`.

| Endpoint | Job |
|---|---|
| `POST /mcp` | The MCP server over Streamable HTTP, with the tools under "MCP tools". |
| `GET /.well-known/oauth-protected-resource/mcp` | Tells the app where to sign in (RFC 9728). |
| `GET /.well-known/oauth-authorization-server` | Lists the authorize, token and register endpoints (RFC 8414). |
| `GET /authorize`, `POST /token`, `POST /register` | The existing `/signin` page, then one consent line: "Let claude.ai show islands on your dock?" Cloudflare's `workers-oauth-provider` library covers the OAuth side and DCR. Its CIMD support was not confirmed; claude.ai falls back to DCR. |
| `POST /v1/island/<id>`, `POST /v1/island/<id>/clear`, `POST /v1/ask`, `GET /v1/ask/<ask_id>` | The webhook, as under "Webhook", with `/v1/` in front. |
| `GET /v1/dock` | The dock's WebSocket, signed in with its device token, into the account's Durable Object. |

### A standard other apps can use

1. One body: the island JSON from `GUIDELINES.md`, "Build an island", frozen as island v1. The same JSON on the local inbox, the webhook and MCP.
2. A JSON Schema of it at `/schema/island-v1.json`, used as `show_island`'s `inputSchema`, so any model sees the field rules before it calls. The rules a schema cannot say (the order of parts, segments) come back as refusals.
3. One validator: the checks in `spike/src/integrations/custom.rs` (`read` and what it calls) move into a small crate built for the dock and, as WASM, for the Worker. Both refuse with the same words, and there is no second validator in TypeScript to drift. The checks use the dock's `status`, `settings` and `icon` types, which move with them. About 1 day.
4. Versions: new optional fields stay v1. A breaking change gets `/v2/` routes, and v1 keeps working.

### Before real users connect

Our own domain comes first. Every user's app saves the connector URL, and `resource` must match it exactly, so moving off `workers.dev` later breaks every connection.

### If this is picked up again

Start with a half-day spike on `workers.dev`: OAuth plus a `/mcp` whose `show_island` only logs the call. Add it as a custom connector in claude.ai, Duet and Grok. It answers the two open points: whether claude.ai connects cleanly, and whether Duet calls custom connectors at all. Then follow "Order of work", with the validator crate before the server checks bodies.

## Open questions

| Question | Notes |
|---|---|
| Server stack | Cloudflare Workers with one Durable Object per account holding that account's sockets. Decided 2026-12-02 with the rest of the online services (`DISTRIBUTION.md`, "Private beta"). |
| Sign-in provider | Whatever runs accounts must act as an OAuth authorization server that claude.ai and ChatGPT can register with. The beta's accounts are our own Worker, so the MCP door adds that OAuth server there; check Cloudflare's OAuth provider library for Workers before building it. |
| Free tier | Proposal: cloud bridge paid, local inbox free. |
| Local MCP | The same tool list over stdio (`marbles-cli mcp`) would let Claude Desktop's chat drive the dock with no server. About 1 day. Only if someone asks. Unlike the cloud bridge, it needs no server, so it fits the 2026-12-03 call to stay local. |
| Phone answers | The dock is the PC. If the PC is off, an `ask` waits. Answering from a phone is a separate product question. |
