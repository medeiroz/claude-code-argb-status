import test from "node:test";
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { tempHome, freePort, request, until, sleep } from "./helpers.mjs";
import { settings } from "../plugin/service/settings.mjs";

const HOOK = fileURLToPath(new URL("../plugin/scripts/hook.mjs", import.meta.url));

function runHook(input, env) {
	return new Promise((resolve) => {
		const child = spawn(process.execPath, [HOOK], { env: { ...process.env, ...env } });
		let output = "";
		child.stdout.on("data", (c) => { output += c; });
		child.stderr.on("data", (c) => { output += c; });
		child.on("close", (code) => resolve({ code, output }));
		child.stdin.end(typeof input === "string" ? input : JSON.stringify(input));
	});
}

async function environment(t) {
	const httpPort = await freePort();
	const env = { ARGB_STATUS_HOME: tempHome(), ARGB_STATUS_HTTP_PORT: String(httpPort), ARGB_STATUS_UDP_PORT: String(await freePort()) };
	t.after(() => request(httpPort, "POST", "/shutdown", { body: {} }).catch(() => {}));
	return { env, httpPort };
}

const up = (port) => request(port, "GET", "/health").then(() => true, () => false);

test("starts the service when needed, delivers the event and stays silent", async (t) => {
	const { env, httpPort } = await environment(t);
	const result = await runHook({ hook_event_name: "PermissionRequest", session_id: "s9", tool_name: "Bash", cwd: "C:/a" }, env);
	assert.deepEqual(result, { code: 0, output: "" });
	// O servico precisa sobreviver ao hook que o iniciou.
	const state = await until(async () => (await up(httpPort)) && (await request(httpPort, "GET", "/state")).json);
	assert.deepEqual(state.sessions.map((s) => [s.session, s.effect]), [["s9", "attention"]]);
});

test("closing a session does not start the service", async (t) => {
	const { env, httpPort } = await environment(t);
	assert.deepEqual(await runHook({ hook_event_name: "SessionEnd", session_id: "s9" }, env), { code: 0, output: "" });
	await sleep(500);
	assert.equal(await up(httpPort), false);
});

test("unreadable input never disturbs Claude Code", async (t) => {
	const { env } = await environment(t);
	assert.deepEqual(await runHook("isto nao e json", env), { code: 0, output: "" });
});

const registered = () => JSON.parse(readFileSync(new URL("../plugin/hooks/hooks.json", import.meta.url), "utf8")).hooks;
// Os unicos que abrem um processo: ligam o servico se ele estiver parado.
const STARTERS = ["SessionStart", "UserPromptSubmit"];

test("registers only hooks that can never block or replace Claude's behaviour", () => {
	const hooks = registered();
	for (const banned of ["WorktreeCreate", "WorktreeRemove", "PreSkillShellCommand", "PreModelSwitch", "MessageDisplay"]) {
		assert.equal(banned in hooks, false, banned);
	}
	// Sem filtro: a pessoa pode criar uma regra para qualquer ferramenta.
	assert.equal("matcher" in hooks.PreToolUse[0], false);
	for (const [event, groups] of Object.entries(hooks)) {
		for (const handler of groups.flatMap((g) => g.hooks)) {
			// "continue" e o padrao: sem esta chave, uma falha nunca barra nada.
			assert.equal("onFailure" in handler, false, event);
		}
	}
});

test("only the start of a session and each message open a process", () => {
	for (const event of STARTERS) {
		const [handler] = registered()[event][0].hooks;
		assert.equal(handler.type, "command", event);
	}
	// A abertura espera o servico ligar; assim os eventos seguintes ja o encontram.
	assert.equal("async" in registered().SessionStart[0].hooks[0], false);
	assert.equal(registered().UserPromptSubmit[0].hooks[0].async, true);
});

test("every other hook goes straight to the service, with a short wait", () => {
	const url = `http://127.0.0.1:${settings({}).httpPort}/hook`;
	for (const [event, groups] of Object.entries(registered())) {
		if (STARTERS.includes(event)) { continue; }
		const handlers = groups.flatMap((g) => g.hooks);
		const timeout = event === "SessionEnd" ? 1 : 2;
		assert.deepEqual(handlers, [{ type: "http", url, timeout }], event);
	}
});

test("the events a rule can use are exactly the registered hooks", async () => {
	const { EVENTS } = await import("../plugin/service/config.mjs");
	const { hooks } = JSON.parse(readFileSync(new URL("../plugin/hooks/hooks.json", import.meta.url), "utf8"));
	assert.deepEqual([...EVENTS].sort(), Object.keys(hooks).sort());
});
