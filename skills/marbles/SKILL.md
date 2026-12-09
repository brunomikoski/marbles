---
name: marbles
description: Put things on the Windows taskbar with Marbles, the glass widget bar in the taskbar's empty space. Use when the user asks to add, change, remove or fix a marble; to show a price, an exchange rate, a number, headlines, a countdown or a job's progress on the taskbar; asks which marbles would suit them; asks to connect another AI agent (OpenCode, Aider, Gemini CLI) to the taskbar; asks how Marbles works; or mentions Marbles, Smart Dock or marbles-cli. Also in Portuguese ("colocar na barra de tarefas", "criar uma marble", "mostrar a cotação", "que marbles eu poderia ter", "como funciona o Marbles").
---

# Marbles

Marbles shows small glass capsules, called marbles, in the empty part of the Windows taskbar. A marble shows one or two short values, and hovering it opens a card with more. Marbles draws everything. You never draw, open a window or touch the taskbar: you hand Marbles JSON, and it picks the look, the size and the place.

Talk to the user in their language, and write the marble's text in it too, with their number format (`R$ 1.234,56` in Brazil).

## Before anything

1. Find the command. In an installed Marbles it is `%LOCALAPPDATA%\Marbles\current\marbles-cli.exe`, and it is not on the PATH: call it by its full path every time (Bash: `"$LOCALAPPDATA/Marbles/current/marbles-cli.exe"`). This skill writes it as `marbles-cli`.
2. Run `marbles-cli state`.
   - "Smart Dock is not running": Marbles is closed. Ask the user to open Marbles from the Start menu, then try again.
   - "Sign in to Marbles first.": ask the user to click the "Sign in to Marbles" marble on the taskbar.
3. Before you build or change a marble of your own, run `marbles-cli guide` and read its "Build an island" section in full. It is the rulebook of the Marbles version on this PC, and the dock refuses anything that breaks it. This skill only says which road to take.

## Pick the road

Take the first one that fits.

1. **A built-in marble already does it.** Change its settings and build nothing.

   | Marble | id | Its settings |
   |---|---|---|
   | Markets | `markets` | Crypto coins and currency pairs (dollar, euro or pound in reais, and more); crypto shown in US dollars, euros or reais |
   | World clock | `clocks` | Cities |
   | Calendar | `calendar` | Which calendars show, iCal links (Google, Outlook, iCloud), the heads-up time |
   | Claude Code, Codex, Antigravity | `claude`, `codex`, `antigravity` | Usage limits when idle, the current step |
   | Now playing | `media` | Nothing to set |

   `marbles-cli settings markets` prints the fields, every choice and the current values. A field that takes several choices takes the whole list, so start from the current values. To swap the euro for the dollar while the user watches `["btc","eur-brl"]`: `marbles-cli settings markets '{"watch":["btc","usd-brl"]}'`. Then make sure the marble shows (see "Show it" below). If no choice fits, take road 2.
2. **The data comes from the web and changes by itself** (a commodity price, a rate Markets lacks, headlines, a web dashboard): a package kept fresh by a refresher on this PC. See "Build a data marble" below.
3. **The data comes from a job on this PC** (a render, an export, a script the user runs): the job writes the package as its last step. For a task with a start and an end, post an `activity` island while it runs instead, with `marbles-cli send island/<id> '<json>'`: it joins the taskbar by itself and leaves when it is done. The guide's "Keep it up to date" says how.
4. **The data lives only in the cloud** (a claude.ai routine, a web service): it cannot reach this PC. Something on this PC fetches it and writes the package, as in road 2.
5. **Another AI agent** (OpenCode, Aider, Gemini CLI, any AI coding tool besides the three above): connect it so its marble works like the Claude Code one. Read the guide's "Connect an AI agent" in full and follow it; it replaces the island roads above. If the guide has no such section, the user's Marbles is older than the agent route: tell them to update it first.

Then pick the kind. A `widget` is always calm, so data that can need the user (a site that is down, a failed build) is an `own` island instead: it may turn yellow (`attention`) or red (`alert`), joins the taskbar by itself with no Show tick, and puts its card rows in `items`, `tiles` or `agenda`. The guide's "Kinds of island" and "One example per kind" have both. On an own island, a tile can carry `"tone": "alert"` (something is down or failed) or `"attention"` (the user must act), so the card marks the tile that needs the user; send `"calm"` or leave it out for the rest. A widget's tiles never take a tone, and the dock refuses one.

## Build a data marble

1. **Pick the id**: `a-z`, `0-9` and `-`, up to 32 characters (`arroba`, `ai-news`). The file `<id>.json` in `%LOCALAPPDATA%\Marbles\data\packages\` is the marble `island/<id>`.
2. **Get the data once by hand** and show the user the value and its source before you build anything around it. Prefer the most official source. Say so when it is a web page with no API: a page can change and break the refresher.
3. **Write the body.** The guide's "Body" lists every field and "Pick a card shape" maps asks to card blocks. A widget is always calm: up or down shows as ▲ or ▼ in the text, never as a colour (the card's `hero`, `bars` and `strip` use the island's `accent`). The marble shows its parts with up to 18 characters per text; the card holds `hero` (a big KPI, optional badge and 2–16 point mini `series` with `style: "bars"` or `"line"`), `bars` (up to 6 ranked rows with optional `fill` bars), `strip` (2–30 pill cells for uptime, streaks or activity), `tiles` (up to 6 values; 4 arrange as 2×2), `meters` (up to 6 quota/budget bars turning red at 80%), `agenda` (up to 32 timed lines), `notes` (up to 8 clickable lines), `phases` (a 2–8 stage progress bar), `checklist` (up to 8 task rows), `callout` (a titled summary card), or `pages` (2–12 switchable views). Attach an `"open"` link to `hero`, `strip`, and each row, tile, agenda line or note whenever that item has a dashboard, product or article page so clicking any item on the card takes the user straight there.

   ```json
   { "kind": "widget", "title": "Coffee price", "summary": "Coffee price from prices.example.com, once a day",
     "accent": "#C98A4B",
     "parts": [["glyph", "chart"], ["title", "R$ 1.234,56"], ["detail", "▲ 0,8%"]],
     "hero": { "value": "R$ 1.234,56", "note": "60 kg bag · updated 18:02", "badge": "▲ 0,8%", "style": "line",
               "series": [1190, 1205, 1198, 1215, 1222, 1225, 1234.56], "open": "https://prices.example.com/coffee" },
     "tiles": [
       { "key": "week", "label": "7 dias", "value": "▲ 2,1%" },
       { "key": "month", "label": "30 dias", "value": "▼ 1,4%" } ] }
   ```

   Headlines go in an agenda, one line per story: `{ "key": "s1", "when": "09:12", "name": "<headline>", "note": "<source>", "open": "<article link>" }`.
4. **Save it as the package** (the guide's "Packages" has the details). Write the whole file in UTF-8 (a byte order mark is fine) under another name, and rename it over the old one, so the dock never reads half a file. The marble changes within a second.
5. **Check that the dock took it**: `marbles-cli send package/<id> '{}'`. It reads the file again and prints `ok`, or prints the reason and the rule it broke and exits 1. Always pass `'{}'`: with no body, `send` waits for input and a refresher hangs until the dock stops it. A refused file keeps the last good marble, so fix the file, write it again and check again.

   ```powershell
   $dir = "$env:LOCALAPPDATA\Marbles\data\packages"
   Copy-Item body.json "$dir\coffee.json.tmp"
   Move-Item "$dir\coffee.json.tmp" "$dir\coffee.json" -Force
   & "$env:LOCALAPPDATA\Marbles\current\marbles-cli.exe" send package/coffee '{}'
   ```
6. **Show it** (see "Show it" below).
7. **Look at it**: `marbles-cli card open island/<id>`, wait a second for the card to finish rising (a shot taken sooner shows empty glass), then `marbles-cli shot <file.png>` and inspect the image: check for unintended `…` clipping, balanced tile rows (2, 3, 4 or 6), readable `accent` contrast, and clean hierarchy, then `marbles-cli card close`.
8. **Keep it fresh** (below). Then tell the user in plain words what the marble shows, how often it updates, what that costs and how to remove it.

For a quick one-off marble that needs no file, `marbles-cli send island/<id> '@body.json'` posts it directly (keep the quotes: in PowerShell a bare `@body` is a syntax error). It is gone when Marbles restarts.

## Design a great marble

Make custom marbles look indistinguishable from built-ins:

- **Capsule craft (the taskbar strip):**
  - Keep capsule text under ~12 characters so it never crowds neighboring marbles.
  - Lead with the scannable value (`["title", "$4,486"]`, `["detail", "+21%"]`) rather than repeating the marble's name when the glyph already identifies it.
  - Give every domain or brand marble a crisp single-colour SVG `icon` path and a harmonious `accent` hex instead of defaulting to `["glyph", "chart"]` on white.
  - Use a `usage` or `progress` ring as the first part for budgets, quotas, and running jobs; use `divider` to pair two compact figures side by side.
- **Pick the right card composition:**
  - *KPI + trend + breakdown:* `hero` (`style: "line"` for continuous trends like prices or traffic; `"bars"` for discrete buckets) + `bars`.
  - *Quotas / budgets / capacity:* `meters` (bar turns red automatically at 80%; omit `note` when self-explanatory).
  - *Uptime / streaks / build cadence:* `strip` (numbers `0..1` on a calm `widget`; `"success"`, `"attention"`, `"alert"` cells on `own`).
  - *Comparisons:* `tiles` in counts of 2, 3, 4 (2×2 grid) or 6 — avoid 5 (leaves an awkward gap).
  - *Multi-period or multi-site:* `pages` (e.g. `Today` / `7 days` / `30 days`, or `Prod` / `Staging`).
  - *Digests / schedules:* `notes` (grouped under `"heading": true`) or `agenda` (with `"hot": true` when imminent).
- **Finish it like a built-in:**
  - The capsule, `hero` and first `tile` each add something new, rather than one label and number shown three times.
  - Every item with a web page gets its `"open"` link, so it glows on hover; items without one stay flat.
  - Calm data shows direction with ▲ / ▼, never green or red; `own` tones are for action and blockers.

## Keep it fresh

A refresher repeats step 2 and rewrites the package. Ask the user before you set one up, and tell them how often it runs.

- **How often:** as often as the source changes, and never more than every 5 minutes. A daily price: once a day. Headlines: every few hours.
- **A source with an API or a feed (JSON, RSS):** a small PowerShell script that the dock runs, never a Windows scheduled task. It costs nothing to run, and the dock runs it only while Marbles runs, the marble is on the taskbar and no game or other app is fullscreen. Save it as `<id>.ps1` in the packages folder, beside the package. It fetches, writes the package with step 4's rename and ends with step 5's check and `exit $LASTEXITCODE`, so a refused file shows on the marble's card as a failed check. Write ▲ and ▼ in it as `[char]0x25B2` and `[char]0x25BC` (see "Pitfalls").
  1. Name the script in the package the script writes, in minutes from 5 to 10080: `"refresh": { "script": "coffee.ps1", "every": 1440 }`.
  2. Write the package once by hand (or run the script once) and check it as in step 5.
  3. The dock runs nothing until the user turns on "Keep up to date" in the marble's gear. When the user asked you for the refresher, turn it on for them: `marbles-cli pick set:island/<id>:~refresh`. It is a toggle: a second run turns it off. The first run starts at once.
  4. After a few seconds, `marbles-cli state` lists the check under `refresh`: `failures` above 0 and `said` mean it failed. What the script printed is in `refresh\<id>.log`, beside the packages folder.

  The guide's "Let the dock run your refresher" has the rules: one run at a time, 2 minutes at most, 10% of the processor, and a failed run waits longer before the next.
- **A messy page, or a pick that needs judgment** (the 5 stories that matter today, a price read off a page with no API): a scheduled AI task that runs on this PC, such as a Claude Desktop scheduled task. Its prompt fetches, decides, rewrites the package and checks it as in step 5. Each run spends some of the user's AI usage: say so. Run it once while the user watches, so they can approve the commands it needs (`marbles-cli`, `powershell.exe`): a run with nobody there may stop at a permission prompt. If it cannot run unattended, use a script instead.
- **An AI task the user already has** (a Claude task that already gathers this data): add one step to it instead of a second task. Write a small script that turns the task's output into the package and runs step 5's check, and add one line to the task's prompt that runs the script and reports any output other than `ok`. Ask the user before you change their task.
- Never a cloud routine: it cannot reach this PC.
- An API key or password never goes in the package, the script or the script's output. The guide's "Let the dock run your refresher" shows how the user saves it once, encrypted for their Windows account, and how the script reads it.
- `accent` also colours the hero's badge and chart: never a tone's yellow, green or red, so a rise never reads as a success.
- When a fetch fails, write nothing: the marble keeps its last value. Put when the value was updated in a tile or agenda note, so an old value reads as old.
- **Say how long a value stays true:** put `"fresh_for": <minutes>` in the package, a little above the refresher's interval (`90` for an hourly task, `1500` for a daily one). If the task stops (turned off, the PC slept through it, the script broke), the marble dims and its card says "Not updated since 14:00" instead of showing an old value as current. The next write brings it back. It counts from the file's own write time, also across a Marbles restart. Allowed: 0.1 to 10080 minutes.
- **Show it only after an update:** for a value worth a glance only when it changes, put `"show_for": <minutes>` in the package (`10` for an hourly visitors check). The marble slides in when the file is written, stays that long, then slides off until the next write, keeping its place. The user can keep it with "Keep on the dock between updates" in its gear. Allowed: 0.1 to 10080 minutes.
- **Show it until the user has seen it:** for news worth one look (a new sign-up, a new order, a new crash report), put `"show_for": "seen"` in the package and write the file only when there is something new. The marble slides in, stays until the user hovers it and its card closes, then slides off until the next write, also across a Marbles restart. Its card needs `items`, `tiles`, `agenda`, `hero`, `phases`, `checklist`, `callout`, `bars`, `strip`, `meters`, `notes` or `pages`, or the dock refuses the file.

## Show it

A **widget** you push or package waits until the user ticks it under "Show". `activity` and `own` islands join the taskbar by themselves. When the user asked you for the widget, tick it for them once:

1. Run `marbles-cli state` and look for `"island/<id>"` in the `ids` of the entries under `islands`.
2. Only if it is missing, run `marbles-cli pick show:island/<id>`. It is a toggle: a second run hides the marble again. It prints the dock's state, not `ok`.

A built-in marble shows the same way: `marbles-cli pick show:markets`.

Then check the room. A new marble joins the group by the tray when that stretch has room for every marble's text; the marbles there shift along to make room. Otherwise it lands beside the group in the nearest stretch that has room, without moving that group, and keeps that spot (`placed` turns true). Only when no stretch has room do all marbles go round, the user's own too, and a text that grows later can still crowd a stretch. Run `marbles-cli state`: if any island has `"round": true`, meaning it is drawn smaller than usual for lack of room, tell the user and offer to shorten your marble's text or to move it with `marbles-cli move island/<id> <x>`. `bars` lists each taskbar's free stretches in screen pixels, while `x` counts pixels at 100% scale: divide by that bar's `scale`. Never move the user's own marbles. Keep your marble's text short, about 12 characters, so it fits on a crowded taskbar.

## Change or remove

- **Change:** write the package again (steps 3 to 5). Settings the marble declares (the guide's "Settings for your island") keep the user's choices across rewrites.
- **Remove:** delete `<id>.json` from the packages folder, which also stops its refresher, and its `<id>.ps1`. With the user's yes, remove its AI task too.
- **Disconnect an AI tool, or remove Marbles:** the gear of the Claude or Antigravity marble has Disconnect, `marbles-cli disconnect` undoes every Connect at once, and uninstalling Marbles from Windows Settings, Apps does the same. Each backs up the file it changes. An agent you connected yourself keeps its adapter: see the guide's "Remove the adapter".

## Pitfalls

- A widget has no `items`. Card content goes in `hero`, `phases`, `checklist`, `callout`, `bars`, `strip`, `tiles`, `meters`, `agenda`, `notes` or `pages`. Do not mix `pages` with top-level card sections.
- The first part is a glyph (`spark`, `star`, `check`, `clock`, `calendar`, `chart`, `music`, `mic`, or `icon` for the marble's own icon) or a meter. One title and one detail per segment. Meters run from 0 to 1, not 0 to 100.
- Unknown fields are refused, so a typo fails at once. The guide's "Rules the dock enforces" lists every rule.
- PowerShell: `ConvertTo-Json` needs `-Depth 6`, or deeper lists come out as text, and `@(@("glyph","chart"))` flattens to one list: write `@(,@("glyph","chart"))`, or write the JSON as a here-string. In a list the comma binds before `+`, so `@('title', $a + ' slow')` has three elements and the dock refuses it: write `@('title', "$a slow")`.
- Windows PowerShell 5.1 (`powershell.exe`, which runs the dock's `.ps1` refreshers) reads a `.ps1` saved without a byte order mark as ANSI, so a literal ▲ in the script reaches the marble as "â–²". In a script, spell symbols out (`[char]0x25B2` for ▲, `[char]0x25BC` for ▼, `[char]0x2026` for …), or save the `.ps1` as UTF-8 with a byte order mark. JSON files are safe either way.
- Text over the limits is cut with "…" by the dock. Send the full text and put the most useful words first.

## When the user asks which marbles to make

1. Start from what you already know about them: this conversation, your memory and their instruction files. Never read their browser history, mail or files to find ideas.
2. Ask at most three short questions, in one message: what they look up several times a day (a price, a rate, a site, a delivery, a build), which places and meetings matter to them, and what they wait on. Skip a question you can already answer.
3. Suggest up to five marbles, cheapest first, in the order of "Pick the road": settings for a built-in marble, then a script the dock runs for free, then an AI task, which spends some of their AI usage on every run. Give each one line: what it shows, where the data comes from, how often it updates and what that costs.
4. Build only the ones they pick, one at a time.

## When the user asks how Marbles works

- Hover a marble: its card rises. Click it: it opens what it shows (a session, a meeting, a link).
- Drag a marble along the taskbar to move it. Drop it on another to merge them; press and hold a merged one to pull a piece out. Pull one up off the taskbar and let go to take it off the dock; right-click, Show brings it back.
- The gear at the card's top right holds that marble's settings. Right-click a marble for Show (add or hide marbles), Merge with, Pause alerts, Open log and Quit.
- Click the Marbles icon next to the clock for Marbles Settings: turn marbles on or off, browse what is available, start with Windows.
- Yellow means something needs you, red means something is blocked, green means something just finished. A price never turns green or red.
