import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { startService } from "../plugin/service/server.mjs";
import { DEFAULTS } from "../plugin/service/config.mjs";
import { tempHome, freePort, receiver, request, until, sleep } from "./helpers.mjs";

// Efeito de cor firme nos testes: piscar muito devagar fica aceso o teste inteiro.
const STEADY = { effects: DEFAULTS.effects.map((e) => ({ ...e, style: "blink", periodMs: 60_000, times: 1 })) };

async function setup(t) {
	const home = tempHome();
	writeFileSync(join(home, "config.json"), JSON.stringify(STEADY));
	const lights = await receiver();
	const httpPort = await freePort();
	const service = await startService({ home, httpPort, udpPort: lights.port, reloadMs: 100 });
	t.after(async () => { await service.close(); lights.close(); });
	const send = (event, extra = {}) => request(httpPort, "POST", "/event", {
		body: { event, session: "s1", agent: "", tool: "", sub: "", cwd: "C:/a", ts: Date.now(), ...extra },
	});
	return { home, lights, httpPort, service, send };
}

test("an event reaches the lights, and silence follows when it is cleared", async (t) => {
	const s = await setup(t);
	await sleep(150);
	assert.equal(s.lights.packets.length, 0, "nada a dizer, nada enviado");

	assert.equal((await s.send("PermissionRequest", { tool: "Bash" })).status, 204);
	const packet = await until(() => s.lights.packets[0]);
	assert.match(packet, /^CARG1:500:590a00ff/);

	await s.send("PostToolUse", { tool: "Bash" });
	await sleep(100);
	const count = s.lights.packets.length;
	await sleep(200);
	assert.equal(s.lights.packets.length, count);
});

test("reports the sessions it is following", async (t) => {
	const s = await setup(t);
	await s.send("StopFailure");
	const { json } = await request(s.httpPort, "GET", "/state");
	assert.equal(json.sessions[0].effect, "error");
});

test("remembers the tools and folders it has seen, even after restarting", async (t) => {
	const s = await setup(t);
	await s.send("PostToolUse", { tool: "mcp__notion__search", cwd: "C:/projeto" });
	await s.send("PostToolUse", { tool: "Bash", cwd: "C:/projeto" });
	await s.send("PostToolUse", { tool: "Bash", cwd: "C:/projeto" });
	// O nome do servidor de um formulario nao e uma ferramenta.
	await s.send("Elicitation", { tool: "servidor", cwd: "C:/outro" });
	const expected = { tools: ["Bash", "mcp__notion__search"], projects: ["C:/outro", "C:/projeto"] };
	assert.deepEqual((await request(s.httpPort, "GET", "/config")).json.seen, expected);

	await s.service.close();
	// Outra porta: o cliente de teste poderia reaproveitar a conexao ja fechada.
	const port = await freePort();
	const again = await startService({ home: s.home, httpPort: port, udpPort: s.lights.port });
	t.after(() => again.close());
	assert.deepEqual((await request(port, "GET", "/config")).json.seen, expected);
});

test("tells the page which events take tools or can repeat", async (t) => {
	const s = await setup(t);
	const { meta } = (await request(s.httpPort, "GET", "/config")).json;
	assert.ok(meta.events.includes("Stop") && meta.toolEvents.includes("PostToolUse") && meta.repeatable.includes("PreCompact"));
});

test("refuses requests that did not come from this computer's own page", async (t) => {
	const s = await setup(t);
	const rebinding = await request(s.httpPort, "GET", "/state", { headers: { host: "evil.example" } });
	const crossSite = await request(s.httpPort, "POST", "/test", { body: { effect: "done" }, headers: { origin: "https://evil.example" } });
	const formPost = await request(s.httpPort, "POST", "/test", { body: "effect=done", headers: { "content-type": "text/plain" } });
	assert.deepEqual([rebinding.status, crossSite.status, formPost.status], [403, 403, 415]);
});

test("rejects bad input without stopping", async (t) => {
	const s = await setup(t);
	assert.equal((await request(s.httpPort, "POST", "/event", { body: "{" })).status, 400);
	assert.equal((await request(s.httpPort, "POST", "/event", { body: "null" })).status, 400);
	assert.equal((await request(s.httpPort, "POST", "/event", { body: "x".repeat(300_000) })).status, 413);
	assert.equal((await request(s.httpPort, "GET", "/health")).status, 200);
});

test("saves a configuration and applies it at once", async (t) => {
	const s = await setup(t);
	const saved = await request(s.httpPort, "PUT", "/config", { body: { ...STEADY, brightness: 100 } });
	assert.equal(saved.status, 200);
	assert.equal(JSON.parse(readFileSync(join(s.home, "config.json"), "utf8")).brightness, 100);
	await s.send("PermissionRequest", { tool: "Bash" });
	assert.match(await until(() => s.lights.packets[0]), /^CARG1:500:ff1c00ff/);
});

test("refuses an invalid configuration and explains", async (t) => {
	const s = await setup(t);
	const reply = await request(s.httpPort, "PUT", "/config", { body: { brightness: 900 } });
	assert.equal(reply.status, 400);
	assert.match(reply.json.errors[0], /brightness/);
});

test("picks up a file edited by hand", async (t) => {
	const s = await setup(t);
	writeFileSync(join(s.home, "config.json"), JSON.stringify({ brightness: 100 }));
	await until(async () => (await request(s.httpPort, "GET", "/config")).json.config.brightness === 100);
});

test("previews an effect on request, even during quiet hours", async (t) => {
	const s = await setup(t);
	writeFileSync(join(s.home, "config.json"), JSON.stringify({ ...STEADY, quietHours: ["00:00", "23:59"] }));
	await sleep(250);
	assert.equal((await request(s.httpPort, "POST", "/test", { body: { effect: "done" } })).status, 204);
	assert.match(await until(() => s.lights.packets[0]), /^CARG1:500:005900ff/);
	assert.equal((await request(s.httpPort, "POST", "/test", { body: { effect: "nada" } })).status, 404);
});

// O que o Claude Code entrega num hook HTTP: o evento inteiro, com o conteudo da conversa.
const hookInput = (name, extra = {}) => ({
	hook_event_name: name, session_id: "h1", cwd: "C:/a", tool_name: "Bash",
	tool_input: { command: "segredo-comando" }, transcript_path: "segredo-caminho", ...extra,
});

test("takes the hook input straight from Claude Code, answers nothing and keeps no content", async (t) => {
	const s = await setup(t);
	const reply = await request(s.httpPort, "POST", "/hook", { body: hookInput("PermissionRequest", { prompt: "segredo-mensagem" }) });
	// Qualquer texto na resposta seria lido pelo Claude Code como decisao ou erro.
	assert.deepEqual([reply.status, reply.text], [204, ""]);
	assert.match(await until(() => s.lights.packets[0]), /^CARG1:500:590a00ff/);
	const state = (await request(s.httpPort, "GET", "/state")).text;
	const config = (await request(s.httpPort, "GET", "/config")).text;
	const stored = readFileSync(join(s.home, "seen.json"), "utf8");
	for (const text of [state, config, stored]) { assert.equal(text.includes("segredo"), false); }
});

test("the answer delivered by HTTP ends the wait, even with a very large result", async (t) => {
	const s = await setup(t);
	await request(s.httpPort, "POST", "/hook", { body: hookInput("PermissionRequest") });
	const reply = await request(s.httpPort, "POST", "/hook", { body: hookInput("PostToolUse", { tool_response: "x".repeat(2_000_000) }) });
	assert.equal(reply.status, 204);
	assert.equal((await request(s.httpPort, "GET", "/state")).json.sessions[0].effect, null);
});

test("a hook the service cannot read never turns into an error in the conversation", async (t) => {
	const s = await setup(t);
	for (const body of ["{", "null", "[1]", '{"tool_input":1}']) {
		assert.equal((await request(s.httpPort, "POST", "/hook", { body })).status, 204, body);
	}
	assert.equal((await request(s.httpPort, "GET", "/health")).status, 200);
});

test("other sites cannot post hooks", async (t) => {
	const s = await setup(t);
	const crossSite = await request(s.httpPort, "POST", "/hook", { body: hookInput("Stop"), headers: { origin: "https://evil.example" } });
	const rebinding = await request(s.httpPort, "POST", "/hook", { body: hookInput("Stop"), headers: { host: "evil.example" } });
	assert.deepEqual([crossSite.status, rebinding.status], [403, 403]);
});

test("counts how the events arrived", async (t) => {
	const s = await setup(t);
	await s.send("SessionStart");
	await request(s.httpPort, "POST", "/hook", { body: hookInput("Stop") });
	await request(s.httpPort, "POST", "/hook", { body: "{" });
	assert.deepEqual((await request(s.httpPort, "GET", "/state")).json.received, { command: 1, http: 1 });
});

test("the lights clock only runs while something is playing, and wakes up again", async (t) => {
	const s = await setup(t);
	const idle = async () => (await request(s.httpPort, "GET", "/state")).json.idle;
	assert.equal(await idle(), true);
	for (const turn of [1, 2]) {
		const count = s.lights.packets.length;
		await s.send("PermissionRequest", { tool: "Bash" });
		await until(() => s.lights.packets.length > count);
		assert.equal(await idle(), false, `volta ${turn}`);
		await s.send("PostToolUse", { tool: "Bash" });
		await until(idle);
	}
});

test("the clock stops by itself when an effect or a preview ends", async (t) => {
	const s = await setup(t);
	const idle = async () => (await request(s.httpPort, "GET", "/state")).json.idle;
	const short = DEFAULTS.effects.map((e) => ({ ...e, times: 1, periodMs: 200 }));
	await request(s.httpPort, "POST", "/test", { body: { effect: "done", config: { effects: short } } });
	await until(() => s.lights.packets[0]);
	await until(idle);
	writeFileSync(join(s.home, "config.json"), JSON.stringify({ effects: short }));
	await sleep(250);
	await s.send("Stop");
	assert.equal(await idle(), false);
	await until(idle);
});

test("serves the configuration page", async (t) => {
	const s = await setup(t);
	const page = await request(s.httpPort, "GET", "/");
	assert.equal(page.status, 200);
	assert.match(page.text, /<title>Luzes do Claude Code<\/title>/);
});

test("a second copy cannot take the same port", async (t) => {
	const s = await setup(t);
	await assert.rejects(startService({ home: s.home, httpPort: s.httpPort, udpPort: s.lights.port }), { code: "EADDRINUSE" });
});
