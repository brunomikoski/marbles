import page from "../../showcase/index.html";
import { check } from "./guide";
import { escape } from "./pages";
import { html } from "./respond";
import { structured } from "./site";

export const EMAIL = /^[^@\s]+@[^@\s]+\.[^@\s]+$/;
const EMAIL_LIMIT = 254;
const JOIN = /<div class="join" id="join">[\s\S]*?<\/form>[\s\S]*?<\/div>/;

const marked = structured(page);

function shell(join: string): string {
	return marked.replace(JOIN, () => join);
}

function form(email: string, error: string): string {
	return `<div class="join" id="join">
<p class="say">Marbles is in private beta. Leave your email and we'll send you an invite when there's a spot.</p>
<form method="post" action="/">
<input type="email" name="email" value="${escape(email)}" placeholder="you@example.com" aria-label="Your email" autocomplete="email" maxlength="${EMAIL_LIMIT}" required>
<input class="trap" name="website" tabindex="-1" autocomplete="off" aria-hidden="true">
<button class="go" type="submit">Request an invite</button>
</form>
<p class="error" role="alert">${escape(error)}</p>
<p class="note">We keep only your email, only to invite you. <a href="/privacy">Privacy policy</a></p>
</div>`;
}

function joined(email: string): string {
	return `<div class="join" id="join"><div class="joined" role="status">
<span class="marble done">${check}<b>You're on the list</b></span>
<p class="say">We'll email ${escape(email)} when there's a spot.</p>
</div></div>`;
}

export const home = shell(form("", ""));

export async function join(request: Request, db: D1Database, now: number): Promise<Response> {
	const fields = await request.formData().catch(() => new FormData());
	const typed = fields.get("email");
	if (typeof typed !== "string") {
		return refuse("", "Type your email to get on the list.");
	}
	const email = typed.trim().toLowerCase();
	if (email.length > EMAIL_LIMIT) {
		return refuse("", "That email is too long. Try a shorter one.");
	}
	if (!EMAIL.test(email)) {
		return refuse(email, "That doesn't look like an email. Check it and try again.");
	}
	if (fields.get("website")) {
		return html(shell(joined(email)));
	}
	await db.prepare("insert or ignore into waitlist (email, added_at) values (?, ?)").bind(email, now).run();
	return html(shell(joined(email)));
}

function refuse(email: string, error: string): Response {
	return html(shell(form(email, error)), 400);
}
