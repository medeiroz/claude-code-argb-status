// Servico local: recebe os eventos dos hooks, serve a pagina de configuracao
// e envia a camada de cores ao plugin do SignalRGB por UDP. Escuta somente em 127.0.0.1.
import dgram from "node:dgram";
import http from "node:http";
import { createHash } from "node:crypto";
import { copyFileSync, existsSync, mkdirSync, readFileSync, statSync } from "node:fs";
import { join } from "node:path";
import { DEFAULTS, EVENTS, REPEATABLE, TOOL_EVENTS, loadConfig, mergeConfig, saveConfig, validateConfig } from "./config.mjs";
import { createEngine } from "./engine.mjs";
import { encode, render } from "./frame.mjs";
import { createSeen } from "./seen.mjs";
import { summarize } from "./summarize.mjs";

const TICK_MS = 40;
const TTL_MS = 500;
const MAX_BODY = 256 * 1024;
// Um hook traz o resultado da ferramenta junto (arquivos lidos, capturas de tela).
const MAX_HOOK = 64 * 1024 * 1024;
const PAGE = new URL("./web/index.html", import.meta.url);

function readBody(req, limit = MAX_BODY) {
	return new Promise((resolve, reject) => {
		let size = 0;
		const chunks = [];
		req.on("data", (chunk) => {
			size += chunk.length;
			if (size <= limit) { chunks.push(chunk); }
		});
		req.on("end", () => {
			if (size > limit) { return reject(Object.assign(new Error("corpo grande demais"), { status: 413 })); }
			try {
				const value = JSON.parse(Buffer.concat(chunks).toString("utf8"));
				if (value === null || typeof value !== "object" || Array.isArray(value)) { throw new Error("esperado um objeto"); }
				resolve(value);
			} catch (error) {
				reject(Object.assign(error, { status: 400 }));
			}
		});
		req.on("error", reject);
	});
}

export async function startService({ home, httpPort, udpPort, reloadMs = 2000, onShutdown = () => {} }) {
	mkdirSync(home, { recursive: true });
	const file = join(home, "config.json");
	const modified = () => { try { return statSync(file).mtimeMs; } catch { return 0; } };
	// Identifica o conteudo atual do arquivo, para nao sobrescrever uma mudanca feita por fora.
	const revision = () => (existsSync(file) ? createHash("sha256").update(readFileSync(file)).digest("hex").slice(0, 16) : "none");

	let loaded = loadConfig(file);
	let seen = modified();
	const reload = () => {
		seen = modified();
		const next = loadConfig(file);
		// Um arquivo com erro nao derruba a configuracao que estava funcionando.
		loaded = next.errors.length ? { config: loaded.config, errors: next.errors } : next;
		wake();
	};

	const engine = createEngine(() => loaded.config);
	const seenValues = createSeen(join(home, "seen.json"));
	const received = { command: 0, http: 0 };
	let preview = null;
	let ticker = null;

	const udp = dgram.createSocket("udp4");
	udp.on("error", () => { /* sem o plugin ouvindo, os avisos apenas se perdem */ });

	// O relogio das luzes so roda enquanto ha algo tocando.
	function wake() {
		ticker ??= setInterval(tick, TICK_MS);
	}

	function accept(event) {
		const now = Date.now();
		engine.handle({ ...event, ts: Number.isFinite(event.ts) ? Math.min(event.ts, now) : now }, now);
		seenValues.record(event);
		wake();
	}

	function tick() {
		const now = Date.now();
		let view = engine.view(now);
		let config = loaded.config;
		if (preview && now < preview.until) {
			// O teste aparece sozinho, mesmo com os avisos desligados ou em "nao perturbe".
			const base = preview.config ?? config;
			config = { ...base, enabled: true, quietHours: null, sessions: { ...base.sessions, mode: "priority" } };
			view = { items: [{ session: "teste", effect: preview.effect, since: preview.since, slot: 0, project: "" }] };
		}
		const leds = render(view, now, config);
		if (leds && leds.some((c) => c !== "00000000")) {
			udp.send(encode(leds, TTL_MS), udpPort, "127.0.0.1");
		}
		// Nada tocando: so um novo evento, teste ou configuracao muda isso, e todos religam o relogio.
		if (view.items.length === 0) {
			clearInterval(ticker);
			ticker = null;
		}
	}

	const own = (port) => [`127.0.0.1:${port}`, `localhost:${port}`];

	async function route(req, res) {
		const reply = (status, body, type = "application/json; charset=utf-8") => {
			res.writeHead(status, body === undefined ? {} : { "content-type": type, "cache-control": "no-store" });
			res.end(body === undefined ? undefined : typeof body === "string" ? body : JSON.stringify(body));
		};
		// Bloqueia paginas de outros sites (inclusive por troca de DNS).
		const hosts = own(httpPort);
		if (!hosts.includes(req.headers.host)) { return reply(403, { error: "host nao permitido" }); }
		if (req.method !== "GET") {
			const origin = req.headers.origin;
			if (origin && !hosts.some((h) => origin === `http://${h}`)) { return reply(403, { error: "origem nao permitida" }); }
			if (!String(req.headers["content-type"]).startsWith("application/json")) { return reply(415, { error: "use application/json" }); }
		}

		const path = req.url.split("?")[0];
		switch (`${req.method} ${path}`) {
			case "GET /":
				return reply(200, readFileSync(PAGE, "utf8"), "text/html; charset=utf-8");
			case "GET /health":
				return reply(200, { ok: true, app: "argb-status" });
			case "GET /state": {
				const now = Date.now();
				return reply(200, { sessions: engine.sessions(now), view: engine.view(now), errors: loaded.errors, file, idle: ticker === null, received });
			}
			case "GET /config":
				reload();
				return reply(200, {
					config: loaded.config, defaults: DEFAULTS, errors: loaded.errors, file, revision: revision(),
					seen: seenValues.lists(), meta: { events: EVENTS, toolEvents: TOOL_EVENTS, repeatable: REPEATABLE },
				});
			case "PUT /config": {
				const body = await readBody(req);
				const broken = loadConfig(file).errors;
				if (broken.length) {
					return reply(409, { errors: [`corrija o arquivo antes de salvar: ${broken.join("; ")}`] });
				}
				const expected = req.headers["if-match"];
				if (expected && expected !== revision()) {
					return reply(409, { errors: ["o arquivo mudou fora desta pagina; recarregue antes de salvar"] });
				}
				const errors = validateConfig(mergeConfig(body));
				if (errors.length) { return reply(400, { errors }); }
				if (existsSync(file)) { copyFileSync(file, `${file}.bak`); }
				saveConfig(file, body);
				reload();
				return reply(200, { errors: [], revision: revision() });
			}
			case "POST /event": {
				accept(await readBody(req));
				received.command++;
				return reply(204);
			}
			case "POST /hook": {
				// O Claude Code entrega o evento inteiro; so o resumo e guardado. A resposta e sempre vazia:
				// um erro viraria aviso na conversa e um texto poderia ser lido como decisao.
				try {
					accept(summarize(await readBody(req, MAX_HOOK), Date.now()));
					received.http++;
				} catch { /* evento ilegivel: as luzes apenas nao reagem */ }
				return reply(204);
			}
			case "POST /test": {
				// "config" opcional: testa ajustes ainda nao salvos, sem gravar nada.
				const { effect, config: draft } = await readBody(req);
				const tried = draft === undefined ? null : mergeConfig(draft);
				const errors = tried ? validateConfig(tried) : [];
				if (errors.length) { return reply(400, { errors }); }
				const definition = (tried ?? loaded.config).effects.find((e) => e.id === effect);
				if (!definition) { return reply(404, { error: "efeito desconhecido" }); }
				const now = Date.now();
				preview = { effect, since: now, until: now + definition.times * definition.periodMs, config: tried };
				wake();
				return reply(204);
			}
			case "POST /shutdown":
				reply(204);
				return setImmediate(async () => { await close(); onShutdown(); });
			default:
				return reply(404, { error: "nao encontrado" });
		}
	}

	const server = http.createServer((req, res) => {
		route(req, res).catch((error) => {
			res.writeHead(error.status ?? 500, { "content-type": "application/json; charset=utf-8" });
			res.end(JSON.stringify({ error: error.message }));
		});
	});

	await new Promise((resolve, reject) => {
		server.once("error", (error) => { udp.close(); reject(error); });
		server.listen(httpPort, "127.0.0.1", resolve);
	});

	const watcher = setInterval(() => { if (modified() !== seen) { reload(); } }, reloadMs);

	let closing = null;
	function close() {
		closing ??= new Promise((resolve) => {
			clearInterval(watcher);
			clearInterval(ticker);
			udp.close();
			server.close(() => resolve());
			server.closeAllConnections();
		});
		return closing;
	}

	return { close };
}
