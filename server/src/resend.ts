import { CONTACT } from "./pages";

const API = "https://api.resend.com/emails";
const FROM = "Marbles <hello@marbles.bar>";

export interface Message {
	to: string;
	subject: string;
	html: string;
	text: string;
	headers?: Record<string, string>;
}

export async function send(key: string | undefined, message: Message): Promise<string | null> {
	if (!key) {
		return "no_resend_key";
	}
	let response: Response;
	try {
		response = await fetch(API, {
			method: "POST",
			headers: { authorization: `Bearer ${key}`, "content-type": "application/json" },
			body: JSON.stringify({ from: FROM, reply_to: CONTACT, ...message }),
		});
	} catch {
		return "send_failed";
	}
	if (response.ok) {
		return null;
	}
	return refusal(response);
}

async function refusal(response: Response): Promise<string> {
	const body = await response.json<{ name?: unknown }>().catch(() => null);
	if (typeof body?.name === "string") {
		return body.name;
	}
	return `http_${response.status}`;
}
