# Changelog

Every change a user would notice goes here, newest first. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and versions follow [Semantic Versioning](https://semver.org/). Work in progress sits under Unreleased; a release moves it under its version and date. Each version starts with Highlights: a few short lines in plain words, which What's new, the release emails and marbles.bar/changelog show first.

## [Unreleased]

### Fixed

- PowerShell can check the installer link on marbles.bar without downloading the file.

## [0.1.0-dev.13] - 2026-12-21

### Highlights

- See which chats need a reply. Dismiss old follow-ups without sending a message.
- Search Settings for a marble, city or currency and use the keyboard to choose.
- Browse every chat, meeting and price, even when marbles share a card.
- Weather, Markets and Calendar now tell you when their data is out of date.

### Added

- Search for marbles in Settings. Type part of a name or a task, use the arrow keys or Tab to move, and press Enter to choose. Esc clears the search or takes you back.
- Open the city, market, calendar link or hardware selector directly from a card that needs setting up.
- Use the wheel or arrows to browse long lists of cities, prices, events and custom items. Calendar days and market weeks have separate arrows.
- Choose Dismiss to clear a follow-up question, failed session or finished routine from the card without opening the chat or sending a reply.
- Use the arrows or the mouse wheel to reach every chat on a busy agent card, including when several agents share a marble.
- Marbles' install folder now holds its licence and the licences of the open source code it is built from.

### Changed

- Settings shows more of your selected names, groups related options and keeps your place when you go back. Text, switches and keyboard focus are easier to see on light and dark taskbars.
- Small groups keep an overview. Use the arrows to see full lists, change calendar days, compare market weeks or open hardware history without splitting the group. The gear opens settings for the member on screen.
- Weather shows the temperature unit and labels the rain chances and daily lows and highs. Hardware names the sensors in History and shows how many samples the charts cover.
- Now playing labels a paused track and hides the playback row when the app offers no controls.
- Custom cards show taskbar values and progress percentages. Rows and events without actions no longer respond as links.
- The welcome and crash cards explain what you can copy, what stays on your PC and what opens on GitHub.
- Agent cards distinguish “needs you” from a “follow-up” after a completed turn. Live requests come first and show a timer. A follow-up shows when the agent asked.
- Merged cards name the agent on each row. Working sessions show their elapsed time and current step on separate lines.
- Marbles now gets its updates from its own GitHub page, github.com/brunomikoski/marbles, where every release is listed beside the code.

### Fixed

- Opening a text-only update now counts as reading it. Content hidden behind a question or a meeting reminder stays unread.
- Marbles spaces out requests to the same service and pauses that service for a minute if it reports too many requests.
- Weather, Markets and Calendar flag old or missing readings. Switching cities or assets no longer lets a late reply replace the new selection.
- Opening a calendar event or custom link uses the page you clicked. All-day events wrap so you can reach each chip.
- Now playing clears the previous cover when a track changes and can show the new track while its artwork loads.
- Long lists in Settings open on whole rows. Dragging the scrollbar also works when the available height is very small.
- A mouse move no longer redirects Enter in Settings. Pressing one control and releasing on another cancels the click.
- Make it yours and What's new confirm a copy only when the clipboard accepted it. What's new opens at its own size.
- Opening a chat from its marble clears its follow-up question. Once shown, a follow-up also leaves 30 minutes after the turn finished. Permissions still wait for your decision.
- Codex Desktop chats open in the app again, and syncing old chats no longer makes them look newly finished.
- The Claude marble picks up usage even when Desktop creates its first usage file as Marbles starts.
- A click cannot land on a different button if the card changes while you press it.
- `marbles-cli` accepts full monitor IDs and session keys with spaces or special characters.

## [0.1.0-dev.12] - 2026-12-18

### Highlights

- Marbles is free and open source now, with no account and no sign-in.
- Connect Google Calendar from the Calendar marble. The calendars you already linked stay.
- Feedback and crash reports go to GitHub, and Marbles uploads nothing.

### Changed

- Marbles is free and open source now, under the MIT licence. The code is at github.com/brunomikoski/marbles.
- Marbles no longer needs an account: it starts straight into your marbles, with no sign-in and no invite. "Sign out" is gone from the menu and Settings.
- Google Calendar connects from the Calendar marble itself, and the Google calendars you already linked stay connected after the update.
- "Send feedback" opens a new issue on GitHub in your browser, and the Feedback marble is gone.
- After a crash, the crash marble lets you report it on GitHub or open the folder with the log. Marbles no longer uploads anything.
- `marbles-cli type` and `marbles-cli key` are gone, with the card text box that only the Feedback marble used.

## [0.1.0-dev.11] - 2026-12-16

### Highlights

- With two screens, your marbles stay on the screen you put them on after a restart.
- A question you dismissed stays dismissed, and Claude Desktop questions keep their buttons.
- The marbles come back after another app minimizes every window.

### Fixed

- With two or more screens, your marbles stay on the screen you put them on after a restart or a screen waking from sleep. Windows can renumber screens at boot, which sent them all to the other screen.
- A question you dismissed by clicking stays dismissed: when another session finishes or asks something, the card shows the new one instead of bringing the old question back. The old session's row keeps its yellow dot until it stops waiting.
- A Claude Desktop session stops waiting for you once you open it in Claude Desktop, so a question you already read or closed there no longer hangs on the marble.
- When Claude Desktop asks the same question twice in a row, the second one gets its buttons too.
- The marbles come back after Claude takes full control of your screen, or any other app minimizes every window, instead of staying gone until a restart.

## [0.1.0-dev.10] - 2026-12-10

### Highlights

- A new Hardware marble: CPU, GPU, memory and network on the taskbar, with switches to keep your PC awake.
- The meeting heads-up says Join, and a yellow calendar can be dismissed again.
- Paging through a card keeps its arrows where they are.

### Added

- Hardware marble: native Windows CPU, GPU, memory, VRAM, GPU temperature, network throughput, disk usage and battery monitor on the taskbar and in a two-page card with live Overview and 30-sample History sparklines. Pauses sampling automatically when hidden, fullscreen, locked or in economy mode.
- Hardware card switches: keep the PC awake, keep the screen on, switch to High performance and back, and mute the microphone, right on the Overview page. `marbles-cli press` flips them too. Taking the marble off the taskbar lets the PC sleep again.
- Hardware marble setting "Keep updating in games": behind the gear, it keeps measuring while a game or other app fills the screen, so you can watch a game's load on another screen's taskbar, or open the History page after. The marble stays lit while the rest of the dock dims.

### Changed

- The heads-up card before an online meeting says Join ↗, so you can see that a click on it joins the call.
- Clicking a marble's yellow "needs you" row, or the marble itself, turns the marble calm: you've seen it. The row keeps its yellow dot until the session stops waiting. Just hovering keeps the marble yellow.

### Fixed

- Paging through a card no longer moves its arrows or closes it. A card with pages, such as a custom marble's or the Hardware card, opens at the size of its largest page, so the header stays put. The calendar and the markets keep their size while you page.
- A yellow calendar can be dismissed again: while a meeting turns it yellow, its card shows Dismiss, and Join too when the meeting has a link, even before it starts and for meetings without a link.
- Dragging a marble against a yellow one no longer paints it yellow before you drop it there.
- A Claude session no longer shows "waiting for you" after a restart when you already answered it while Marbles was closed, or when its chat is gone.
- When Marbles can't fetch an update, for example just after the PC starts and before it's online, it tries again a minute later instead of 6 hours later.

## [0.1.0-dev.9] - 2026-12-09

### Highlights

- A chat in Claude Desktop can make marbles for you, like Claude Code.
- Hover the Markets marble to see each price over the last 7 days.
- Claude Code and Antigravity show their plan as a checklist while they work.
- Marbles, cards and menus move with smoother, springier motion.

### Added

- Hover the Markets marble to see a small chart of each price: one bar per day for the last 7 days, with how much it moved that week. The arrows at the top step back a week at a time, up to a year.
- AI coding agents (Claude Code, Antigravity, and connected agents) now display their live step plan as an interactive checklist inside the card when active.
- Custom islands gain `phases` (multi-stage progress with badge stacks and action pills), `checklist` (task rows with active spinners, done strikethrough, and tags), `callout` (accent-bordered artifact/summary blocks), and dual-segment `pending` meters.
- A chat in the Claude Desktop app can now make marbles for you, as Claude Code can. Hover the Claude marble and pick Connect Claude Desktop, or run the install line: Marbles adds itself to Claude Desktop after a backup of its settings. Then quit Claude Desktop from its icon by the clock and open it again.
- Disconnect Claude Code, Claude Desktop or Antigravity from the gear of its marble: Marbles backs up that tool's settings and takes out only what it added. Uninstalling Marbles now does the same for all three, and `marbles-cli disconnect` does it from the command line.

### Changed

- Improved visual hierarchy and reading order across native cards: Calendar spotlights the next or live meeting above a scannable time-rail schedule (preserving room/link context alongside countdowns), World Clock shows local time in the header above crisper city tiles with subtle `AM`/`PM` weight hierarchy, Markets shows the active quote currency in the header with tighter KPI hero framing, AI agent rows separate names from right-aligned status pills and muted activity lines, and Now Playing balances track, artist, and total duration contrast.
- Upgraded Marbles' physics and animations across the taskbar and cards: exact analytical springs with out-of-phase capsule micro-nods on state changes and merges, subtle velocity stretch while sliding, tactile press and split-hold compression, pouring rise and calm close on cards, menus, and Settings, bouncy/stretchy switches and segmented tabs, and a responsive volume knob swell.
- Changing numbers on open cards roll only their changed digits smoothly on the GPU, active status labels carry a subtle specular shimmer, Now Playing shows a live equalizer while playing, and round minimal marbles with a glyph + meter show determinate progress around their icon.
- Bar charts on a card are wider when they have few bars, and the earlier bars are easier to see, so a marble's week reads at a glance.
- The calendar card puts all-day events such as holidays in one row of chips at the top and draws your next 3 hours as a strip that unrolls as the card opens, with your next meeting in white, so a busy holiday no longer hides what comes next. A package can do the same with `all_day`, `start` and `end` on its agenda lines.
- Now playing shows back, play or pause and next on the marble for music from the start, also where they were never turned on. A video in a browser tab, such as YouTube, keeps them in the card only. Turn them off with "Buttons on the marble" under the Now playing gear.
- The guide tells your AI to keep a script's API key encrypted for your Windows account, never in the marble's files, and never to colour a marble in the yellow, green or red that mean needs you, failed and finished, so a rising number no longer shows green.

### Fixed

- Hover highlights inside expanded cards align evenly around wrapped notes and multi-line rows and match the rounded corners of tiles, chips, and controls.
- Claude Desktop installed from the Microsoft Store is found: its Code sessions answer from the taskbar, its usage limits show on the Claude marble, and Connect Claude Desktop works. Before, Marbles looked only where the downloaded Claude Desktop keeps its files.
- `marbles-cli card open` for a marble that isn't on the taskbar says so and how to show it, instead of opening another marble's card.
- A package file with an unknown field lists every field a package takes, `id`, `version`, `author` and `refresh` included.

## [0.1.0-dev.8] - 2026-12-08

### Highlights

- Marbles always move aside when an app's button appears on the taskbar.
- Opening Start or Search no longer hides your marbles.
- A long song or video title no longer stretches Now playing across the taskbar.
- Turning off or unplugging a screen no longer keeps Marbles busy.

### Changed

- Marbles tells marbles.bar its version when it signs in and checks in, and the server keeps which days Marbles ran for 90 days, so we can see how often the beta gets used. The privacy policy says so.

### Fixed

- Turning a screen off or unplugging it no longer leaves Marbles busy for minutes, using a lot of CPU: it settles on the screens that are left within a moment.
- Marbles no longer hide as if a game were running when a Windows shell window, such as Start or Search, covers the screen.
- Marbles stay on the taskbar while Start is open. Before, after a while Windows could stop carrying them up with the taskbar, and Start covered them until Marbles restarted.
- Now playing, Calendar and the other built-in widgets show at most 22 characters of each text on the taskbar, like a busy AI marble. Before, a long video title or meeting name stretched the marble, and its card, across the screen.
- Connecting Antigravity no longer overrides Auto mode by forcing permission prompts on every basic tool call; Marbles scopes its `PreToolUse` hook to questions and plan tools and keeps the Antigravity marble yellow when an artifact plan asks for your feedback.
- An app button that keeps changing width on the taskbar, such as a browser tab whose title blinks while taskbar labels are on, costs Marbles a third of what it did, and the marbles beside it no longer slide back and forth: they move into space a button gave up once it has stayed free for 4 seconds.
- Marbles make room every time an app's button appears on or leaves the taskbar. Before, about one time in three they missed it and could sit over the new button until something else moved the taskbar.

## [0.1.0-dev.7] - 2026-12-06

### Highlights

- Settings are simpler: fewer switches, and each marble does the sensible thing on its own.
- Weather needs no key: pick any city, or let it follow you.
- What's new is short now, and it's in the Marbles icon's menu whenever you want it.
- Right-click menus are shorter: drag marbles to move, merge or take them off the taskbar.

### Added

- "What's new" in the Marbles icon's menu by the clock brings back this version's What's new marble and opens it. The full list of changes, for every version, is at marbles.bar/changelog.
- When an update brings new card styles for custom marbles, What's new shows them in a sample card with made-up data, and offers a prompt that asks your AI to use them.

### Changed

- What's new shows a few plain highlights instead of every change, with "See everything that changed" for the rest.
- Marbles Settings opened from the Marbles icon opens above the icon, and from a marble's menu above that marble. Before, it always opened above the last marble you pointed at.
- Marbles Settings groups your marbles into AI Agents, Widgets and Your Marbles, each with a switch to put it on the taskbar.
- Claude Code, Codex and Antigravity always show the step they are on, keep a finished routine until you click it, and show your usage when nothing is working. These were settings before.
- The world clock follows Windows for 12 or 24 hours and shows two cities at a time; Weather follows Windows for Celsius or Fahrenheit until you pick.
- Calendar's meeting heads-up is a switch: on, the card rises 2 minutes before a meeting starts.
- Markets asks which currency to show crypto in only when you watch a coin.
- A custom marble's refresh script runs every 15 minutes, hour, 4 hours or day, and "Check every" shows once "Keep up to date" is on.
- Menus are tighter: the tick column shows only where a row can be ticked.

### Removed

- Hide, Merge with and Reset position in a marble's right-click menu. Drag a marble off the taskbar to hide it, drop it on another to merge, and drag it where you want it. Split apart stays.
- OpenWeather and WeatherAPI keys, and the weather marble's display options. Weather comes from Open-Meteo, which needs no key.
- "Look for apps at startup" and "Reload packages" in Settings. Marbles sets up the apps it finds on first start, and picks up a new package as soon as it is saved.

## [0.1.0-dev.6] - 2026-12-06

### Highlights

- A new Weather marble, with an animated forecast card.
- Marbles your AI builds can show quota bars, history strips and pages.
- Claude Code now works on PCs without Git.
- Closing Claude, Codex or Antigravity clears its marble right away.

### Added

- Weather marble: a native, GPU-animated weather widget with Open-Meteo by default (no API key needed) and configurable OpenWeather or WeatherAPI free keys, automatic IP location or 45+ searchable cities and custom coordinates, a compact animated taskbar badge, and an expanded forecast card with an atmospheric hero scene, key metrics, hourly temperature curve, and 5-day thermal range bars.
- Custom marbles now support `meters` (quota and budget bars), `strip` (pill-bar history for uptime, streaks, or activity), `pages` (switchable card views with the header arrows or scroll wheel), smooth `"line"` sparklines on `hero`, and balanced 2×2 layouts for 4 `tiles`. Static tiles without an `open` link no longer show a hover highlight, and the Marbles AI skill now teaches widget-design craft so AI-built marbles look sharp out of the box.
- Async marbles (Markets, Calendar, Weather, and custom marbles with a refresh script) now show a thin, faint arc circling their capsule while an update runs, including after "Refresh now" in economy mode and "Check now" in Settings. In economy mode, a marble that updates shows at full brightness at once while the others stay faded, then eases back when it is done.

### Fixed

- `marbles-cli` (and the AI clients that use it) gets its answer at once when a call starts a marble's refresh script. Before, it waited until the script ended and then failed with "connection forcibly closed".
- Performance improvements: fixed idle wake loops after sending feedback or crash reports and for closed AI sessions, stopped hidden animation loops and released card/popup visuals when fullscreen or closed, cut redundant Claude transcript disk reads and Calendar idle wakeups, and kept Google token refreshes from blocking the UI thread.

- A closing card always sinks back into its own marble. Before, pointing at another marble while it sank pulled it sideways towards that one.
- Close Codex, the app or a `codex exec` run, and its chats leave the marble, even one waiting for your answer. Before, a Codex chat that ended with a question kept the marble yellow until Marbles restarted. A click on a Codex CLI chat brings its terminal forward instead of the Codex app.
- A closed AI session leaves the marble the moment its app or terminal exits. Before, a finished session could stay until something else updated the marble.
- Claude Code shows on PCs without Git, where it runs its hooks in PowerShell. Before, none of its sessions reached the marble there. Press Connect on the Claude marble once after updating so it switches to the new hooks.
- When the taskbar's buttons shift, marbles move off them as soon as Explorer reports the new buttons, and Marbles never freezes while it waits for Explorer. Before, a busy Explorer could leave marbles covering the buttons for 20 seconds, or freeze Marbles and the taskbar until it was closed.

## [0.1.0-dev.5] - 2026-12-06

### Highlights

- Marbles your AI builds get richer cards: a big number, ranked bars and headlines.
- Clicking one half of a merged marble opens that app.
- Marbles has its own icon in Start and Windows search.
- Closing Antigravity clears its marble right away.

### Added

- Custom marbles you build with your AI now support rich card sections: `hero` (a featured KPI with an optional badge and animated mini bar sparkline), `bars` (a ranked list with animated fill bars and counts), and `notes` (compact clickable bullet lines for headlines or digests).
- When an update introduces new custom marble cards, the What's new card previews them live (`hero` and `bars`) and offers a one-click prompt to ask your AI to upgrade your existing marbles.

### Changed

- An open card is never narrower than the marble it rises from.

### Fixed

- Close Antigravity and its conversations leave the marble, even one waiting for your answer. Before, a question from an Antigravity you had closed kept the marble yellow until Marbles restarted. An Antigravity CLI run leaves the same way once it exits.
- The Marbles icon's menu in the notification area shows only Marbles-wide items. Its Settings entry opened the settings of the last marble you pointed at, which made that marble expand.
- A click on a merged marble goes to the member under the pointer: the Antigravity half opens Antigravity and the Claude half opens Claude. Before, every click went to the first member, or opened the card.
- Marbles has its own icon, a dark marble, in the Start menu, in Windows search and on the installer, instead of the blank window Windows showed before.

## [0.1.0-dev.4] - 2026-12-05

### Highlights

- Connect any AI agent, such as OpenCode, Aider or Gemini CLI, by asking your AI.
- Answer all of Claude's questions from the taskbar, one after another.
- Marbles stay where you put them when the taskbar fills up.
- Marbles catch up as soon as your PC wakes from sleep.

### Added

- Connect any other AI agent, such as OpenCode, Aider or Gemini CLI. Ask your own AI to "connect OpenCode to Marbles": it reads how Marbles works, writes a small adapter for that tool, and the tool gets its own marble that works like Claude's: working, the current step, done, and questions you answer from the taskbar when the tool can wait for an answer. If the tool keeps running but stops reporting, say after an update changed its hooks, its marble says "Stopped reporting", and "Fix it" copies a prompt for your AI to repair the connection.
- Answer every Claude Code question from the taskbar, not just one at a time. When Claude asks several questions at once, the card shows them in turn, "Question 1 of 3" and so on, and moves to the next as you pick. A question that takes more than one answer gets toggle buttons that show a tick when picked, plus a Next or Send button. Claude gets all your answers together, just as if you had answered in Claude Code.

### Changed

- Marbles stay where you put them when the taskbar fills up. The calmest ones shrink to circles in place, and the one that needs you keeps its words. Before, the calmest jumped to another free part of the taskbar, or to another screen, to keep its text, so marbles changed places as apps opened. A marble now moves only when even circles don't fit, and leaves for another screen only when its own taskbar has no room for it at all.

### Fixed

- Turning a screen off, making the taskbar smaller or larger, changing a screen's display scale or switching between light and dark mode no longer leaves the marbles as empty bubbles with no text.
- Marbles stay on the taskbar while the Start menu is open, instead of disappearing under it.
- Marbles catch up when your PC wakes from sleep: they fetch right away, and anything that failed while the network was down is tried again the moment you are back online, instead of waiting up to 30 minutes.
- While Windows Explorer restarts, the marbles step away until the new taskbar is back, instead of floating where the taskbar was.
- An open card no longer takes on the colour of a yellow, green or red marble underneath it. Before, the marble's colour filled a band of the card above it.
- The scrollbar in Settings works with the mouse and touchpad, not only the scroll wheel. Drag it and the list follows, even if the pointer leaves the panel. Click above or below it to move one page. It widens under the pointer so it is easy to hit.

## [0.1.0-dev.3] - 2026-12-04

### Highlights

- Economy mode: alt-tab out of a game and your marbles come back, faded and paused.
- Play, pause and skip right on the Now playing marble.
- Calendar shows more than one Google account.
- Marbles come back properly after a fullscreen game or video.

### Added

- Economy mode. Alt-tab out of a game and your marbles come back, faded, instead of staying hidden until the game closes. They hold off on fetching and refresh scripts while the game still runs, and their card says so: "Updates are paused while Dota 2 runs." Right-click any marble and pick "Refresh now" to update them once. Close the game and they brighten and catch up. In front of the game they still hide. `marbles-cli state` says `"resting": "economy"`.
- Now playing can put back, play or pause and next on the marble itself, for Spotify, TIDAL, a browser tab or any app that plays. Turn on "Buttons on the marble" under the Now playing gear. A button the app doesn't offer stays dimmed, and after a pause the buttons stay so you can resume from the taskbar. A click elsewhere on the marble still opens the player.
- The Calendar marble shows more than one Google account, such as your personal and your work calendars side by side. Pick "Add another Google account" under the Calendar gear and sign in with the other account. Each account lists its own calendars to tick, a calendar both accounts share is read once, and "Disconnect" with the account's address removes it again. An account you add shows its main calendars right away, even if you picked calendars by hand for another one. Your calendar picks reset to Google's own ticks once after this update.

### Changed

- Plainer words in settings and menus. "Keep on the dock when closed" is now "Keep when the app closes" and "Keep on the dock between updates" is "Keep between updates". The world clock and Markets say "Show all in turn" instead of "Alternate on bubble", Browse has "AI agents" and "Yours" tabs, and finding apps reports "Added 2 marbles" instead of "Added 2 detected app(s) to your dock". The old Smart Dock name is gone from the last places it showed.
- Browse has a Media tab, so Now playing no longer shows only under All. The Developer tab is gone so the tabs fit on one row; Demo and Sim are still under All.

### Fixed

- Marbles come back after a fullscreen game or video. They could return as invisible, empty spots on the taskbar until Marbles restarted, and sat under the taskbar for up to 5 seconds before rising above it.
- Marbles started while a game is already fullscreen no longer draws over the game. Before, it hid only once Windows said a fullscreen app had opened, which it says only when that changes.
- A develop build now shows What's new after it updates to the next develop build, such as 0.1.0-dev.1 to 0.1.0-dev.2. Before, two develop builds of the same version counted as equal, so the marble never appeared.

## [0.1.0-dev.2] - 2026-12-04

### Highlights

- The Claude marble shows work still running in the background.
- Claude can build marbles for you even if you connected it before.

### Added

- The Claude marble shows work a session left running in the background after its turn ended: a command started in the background, a background subagent or a Monitor. The marble stays busy and says "in background" (or "2 in background"), and its card row names the work, such as "Wait for the release build". It settles to done once the session hears the work end, and by itself after 30 minutes, or at a Monitor's own time limit, if it never does. Antigravity's background tasks say "in background" the same way and also stop after 30 minutes.

### Fixed

- Claude Code that was already connected to Marbles now gets the Marbles skill too, so Claude can build marbles for you there. Before, the skill came only with the Connect click or `marbles-cli setup`, so a PC whose hooks were already in place never got it. The dock now checks the skill each time it starts, after an update too, and installs or updates it when it is missing or older. It leaves `settings.json` alone, and a Claude Code you haven't connected still changes nothing until you click Connect.

## [0.1.0-dev.1] - 2026-12-04

### Highlights

- The first Marbles beta: small live widgets in the empty space of your taskbar.
- Follow Claude Code, Codex and Antigravity, and answer them from the taskbar.
- Calendar, Now playing, Markets and World clock built in.
- Ask your AI to build marbles of your own.
