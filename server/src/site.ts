export const SITE = "https://marbles.bar";
export const HOST = new URL(SITE).hostname;
export const REPO = "https://github.com/brunomikoski/marbles";
export const SETUP_URL = "https://github.com/brunomikoski/marbles-releases/releases/latest/download/Marbles-win-Setup.exe";
export const INDEXED = ["/", "/guide", "/changelog", "/privacy"];

const FAQ = /<details><summary>([\s\S]*?)<\/summary>([\s\S]*?)<\/details>/g;
const DESCRIPTION = /<meta name="description" content="([^"]+)">/;
const PREVIEW_ALT = "Marbles in a Windows 11 taskbar: Claude asks to run cargo build, with Deny, Always allow and Allow, beside a clock, a meeting and a Bitcoin price";

export const robots = `User-agent: *
Allow: /

Sitemap: ${SITE}/sitemap.xml
`;

export const sitemap = `<?xml version="1.0" encoding="UTF-8"?>
<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">
${INDEXED.map((path) => `<url><loc>${SITE}${path}</loc></url>`).join("\n")}
</urlset>
`;

export function meta(path: string, title: string, description: string): string {
	return `<meta name="description" content="${description}">
<link rel="canonical" href="${SITE}${path}">
<link rel="icon" href="/favicon.ico" sizes="any">
<link rel="apple-touch-icon" href="/apple-touch-icon.png">
<meta property="og:title" content="${title}">
<meta property="og:description" content="${description}">
<meta property="og:type" content="website">
<meta property="og:url" content="${SITE}${path}">
<meta property="og:image" content="${SITE}/og.png">
<meta property="og:image:width" content="1200">
<meta property="og:image:height" content="630">
<meta property="og:image:alt" content="${PREVIEW_ALT}">
<meta name="twitter:card" content="summary_large_image">`;
}

function plain(html: string): string {
	return html.replace(/<[^>]+>/g, "").trim();
}

export function structured(page: string): string {
	const organization = { "@id": `${SITE}/#organization` };
	const data = {
		"@context": "https://schema.org",
		"@graph": [
			{ "@type": "Organization", ...organization, name: "Marbles", url: `${SITE}/`, logo: `${SITE}/apple-touch-icon.png` },
			{ "@type": "WebSite", "@id": `${SITE}/#website`, name: "Marbles", url: `${SITE}/`, publisher: organization },
			{
				"@type": "SoftwareApplication",
				"@id": `${SITE}/#app`,
				name: "Marbles",
				description: DESCRIPTION.exec(page)?.[1] ?? "",
				url: `${SITE}/`,
				image: `${SITE}/og.png`,
				operatingSystem: "Windows 11",
				applicationCategory: "UtilitiesApplication",
				offers: { "@type": "Offer", price: "0", priceCurrency: "USD" },
				license: "https://opensource.org/license/mit",
				publisher: organization,
			},
			{
				"@type": "FAQPage",
				"@id": `${SITE}/#faq`,
				mainEntity: [...page.matchAll(FAQ)].map(([, question, answer]) => ({
					"@type": "Question",
					name: plain(question),
					acceptedAnswer: { "@type": "Answer", text: plain(answer) },
				})),
			},
		],
	};
	const script = `<script type="application/ld+json">${JSON.stringify(data).replaceAll("<", "\\u003c")}</script>`;
	return page.replace("</head>", () => `${script}\n</head>`);
}
