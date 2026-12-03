export function html(body: string, status = 200): Response {
	return new Response(body, { status, headers: { "content-type": "text/html; charset=utf-8" } });
}

export function reply(status: number, error: string, message: string, extra: Record<string, unknown> = {}): Response {
	return Response.json({ error, message, ...extra }, { status });
}
