import page from "../../showcase/index.html";
import { sha256 } from "./jwt";
import { showcaseGate } from "./pages";
import { html } from "./respond";

const COOKIE = "showcase";
const MONTH = 30 * 24 * 3600;

export async function showcase(request: Request, password: string): Promise<Response> {
	if (await admitted(request, password)) {
		return html(page);
	}
	return html(showcaseGate(""));
}

export async function enterShowcase(request: Request, password: string): Promise<Response> {
	const fields = await request.formData().catch(() => new FormData());
	const typed = fields.get("password");
	if (!password) {
		return refuse();
	}
	if (typeof typed !== "string") {
		return refuse();
	}
	if (typed.trim().toLowerCase() !== password.toLowerCase()) {
		return refuse();
	}
	const cookie = `${COOKIE}=${await ticket(password)}; Path=/showcase; Max-Age=${MONTH}; HttpOnly; Secure; SameSite=Lax`;
	return new Response(null, { status: 303, headers: { location: "/showcase", "set-cookie": cookie } });
}

async function admitted(request: Request, password: string): Promise<boolean> {
	if (!password) {
		return false;
	}
	const sent = `${COOKIE}=${await ticket(password)}`;
	const cookies = (request.headers.get("cookie") ?? "").split(";").map((part) => part.trim());
	return cookies.includes(sent);
}

function refuse(): Response {
	return html(showcaseGate("That password isn't right. Check the message the link came in."), 401);
}

function ticket(password: string): Promise<string> {
	return sha256(`showcase:${password.toLowerCase()}`);
}
