// Chamado por todos os hooks. So observa: nunca escreve na saida, nunca falha,
// e nao decide nada sobre permissoes. Inicia o servico se ele estiver parado.
import { spawn } from "node:child_process";
import { mkdirSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { settings } from "../service/settings.mjs";
import { summarize } from "../service/summarize.mjs";

const started = Date.now() - Math.round(process.uptime() * 1000);
const { home, httpPort } = settings();

async function deliver(event) {
	const response = await fetch(`http://127.0.0.1:${httpPort}/event`, {
		method: "POST",
		headers: { "content-type": "application/json" },
		body: JSON.stringify(event),
		signal: AbortSignal.timeout(600),
	});
	return response.status === 204;
}

function startService() {
	mkdirSync(home, { recursive: true });
	spawn(process.execPath, [fileURLToPath(new URL("../service/main.mjs", import.meta.url))], {
		cwd: home, detached: true, stdio: "ignore", windowsHide: true,
	}).unref();
}

try {
	const chunks = [];
	for await (const chunk of process.stdin) { chunks.push(chunk); }
	const event = summarize(JSON.parse(Buffer.concat(chunks).toString("utf8")), started);
	try {
		await deliver(event);
	} catch {
		if (event.event !== "SessionEnd") {
			startService();
			for (let attempt = 0; attempt < 20; attempt++) {
				await new Promise((resolve) => setTimeout(resolve, 100));
				if (await deliver(event).catch(() => false)) { break; }
			}
		}
	}
} catch {
	// Entrada ilegivel ou servico indisponivel: o Claude Code segue normalmente.
}
