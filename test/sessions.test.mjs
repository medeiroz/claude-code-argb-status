// Casos dificeis: subagentes, chamadas paralelas, eventos fora de ordem e varias sessoes.
import test from "node:test";
import assert from "node:assert/strict";
import { createEngine } from "../plugin/service/engine.mjs";
import { mergeConfig } from "../plugin/service/config.mjs";
import { summarize } from "../plugin/service/summarize.mjs";

const raw = (event, ts, extra = {}) => ({ event, session: "s1", agent: "", tool: "", sub: "", call: "", cwd: "", ts, ...extra });

function setup() {
	const config = mergeConfig({});
	const engine = createEngine(() => config);
	let now = 1000;
	const send = (event, extra = {}) => {
		now += 10;
		engine.handle(raw(event, now, extra), now);
	};
	return {
		engine, send, now: () => now,
		shown: () => engine.view(now).items.map((i) => `${i.session}:${i.effect}`),
		wait: (ms) => { now += ms; },
	};
}

const fresh = () => {
	const config = mergeConfig({});
	return createEngine(() => config);
};
const ids = (engine, now) => engine.view(now).items.map((i) => i.effect);

test("a finished turn keeps the wait of a subagent still running in the background", () => {
	const t = setup();
	t.send("PermissionRequest", { tool: "Bash", agent: "bg1" });
	t.send("Stop", { sub: "background" });
	assert.deepEqual(t.shown(), ["s1:attention", "s1:background"]);
});

test("a new message keeps a subagent's wait", () => {
	const t = setup();
	t.send("PermissionRequest", { tool: "Bash", agent: "bg1" });
	t.send("UserPromptSubmit");
	assert.deepEqual(t.shown(), ["s1:attention"]);
});

test("a finished turn with nothing left running clears every wait", () => {
	const t = setup();
	t.send("PermissionRequest", { tool: "Bash", agent: "sub1" });
	t.send("Stop");
	assert.deepEqual(t.shown(), ["s1:done"]);
});

test("the app's internal agents do not light up", () => {
	const t = setup();
	t.send("SubagentStop", { sub: "internal", agent: "x" });
	assert.deepEqual(t.shown(), []);
});

test("a parallel call of the same tool does not end another call's wait", () => {
	const t = setup();
	t.send("PermissionRequest", { tool: "WebFetch", call: "aaa" });
	t.wait(6000);
	t.send("Notification", { sub: "permission_prompt" });
	t.send("PostToolUse", { tool: "WebFetch", call: "bbb" });
	assert.deepEqual(t.shown(), ["s1:attention"]);
	t.send("PostToolUse", { tool: "WebFetch", call: "aaa" });
	assert.deepEqual(t.shown(), []);
});

test("a permission notification without an agent is cleared when the subagent's tool finishes", () => {
	const t = setup();
	t.send("Notification", { sub: "permission_prompt" });
	t.send("PostToolUse", { tool: "Bash", agent: "sub1", call: "aaa" });
	assert.deepEqual(t.shown(), []);
});

test("a permission notification arriving after its answer is ignored", () => {
	const t = setup();
	t.send("PermissionRequest", { tool: "Bash", call: "aaa" });
	t.wait(1000);
	t.send("PostToolUse", { tool: "Bash", call: "aaa" });
	t.wait(5000);
	t.send("Notification", { sub: "permission_prompt" });
	assert.deepEqual(t.shown(), []);
});

test("a wait that arrives late, after its answer, is ignored", () => {
	const engine = fresh();
	engine.handle(raw("PostToolBatch", 2000), 2000);
	engine.handle(raw("PermissionRequest", 1900, { tool: "Bash" }), 2010);
	assert.deepEqual(ids(engine, 2010), []);
});

test("a compaction that arrives after its own end is ignored", () => {
	const engine = fresh();
	engine.handle(raw("PostCompact", 2000), 2000);
	engine.handle(raw("PreCompact", 1900), 2010);
	assert.deepEqual(ids(engine, 2010), []);
});

test("a compaction that never finished ends with the next message or session start", () => {
	for (const next of ["UserPromptSubmit", "SessionStart"]) {
		const t = setup();
		t.send("PreCompact");
		t.send(next);
		assert.deepEqual(t.shown(), [], next);
	}
});

test("a late Stop from the previous turn does not light up", () => {
	const engine = fresh();
	engine.handle(raw("UserPromptSubmit", 2000), 2000);
	engine.handle(raw("Stop", 1900), 2010);
	assert.deepEqual(ids(engine, 2010), []);
});

test("a late older message does not erase a newer failure", () => {
	const engine = fresh();
	engine.handle(raw("StopFailure", 2000), 2000);
	engine.handle(raw("UserPromptSubmit", 1900), 2010);
	assert.deepEqual(ids(engine, 2010), ["error"]);
});

test("a late event does not revive a closed session", () => {
	const engine = fresh();
	engine.handle(raw("SessionEnd", 2000), 2000);
	engine.handle(raw("StopFailure", 1900), 2010);
	assert.deepEqual(engine.sessions(2010), []);
	engine.handle(raw("StopFailure", 2500), 2500);
	assert.deepEqual(ids(engine, 2500), ["error"], "uma sessao retomada volta a valer");
});

test("a compaction asked for after a finish shows at once", () => {
	const t = setup();
	t.send("Stop");
	t.send("PreCompact");
	assert.deepEqual(t.shown(), ["s1:compacting"]);
});

test("a subagent compacting its own context keeps the main failure", () => {
	const t = setup();
	t.send("StopFailure");
	t.send("PreCompact", { agent: "bg1" });
	assert.deepEqual(t.shown(), ["s1:error", "s1:compacting"]);
});

test("a compaction event older than the failure does not erase it", () => {
	const engine = fresh();
	engine.handle(raw("StopFailure", 2000), 2000);
	engine.handle(raw("PreCompact", 1900), 2010);
	// A compactacao comecou antes da falha, entao ja acabou: so a falha aparece.
	assert.deepEqual(ids(engine, 2010), ["error"]);
});

test("between sessions with the same effect the newest comes first", () => {
	const t = setup();
	t.send("StopFailure", { session: "a" });
	t.send("StopFailure", { session: "b" });
	assert.deepEqual(t.shown(), ["b:error", "a:error"]);
});

test("only sessions with something to show take a slot", () => {
	const t = setup();
	for (let i = 1; i <= 7; i++) { t.send("SessionStart", { session: `idle${i}` }); }
	t.send("PermissionRequest", { session: "busy", tool: "Bash" });
	assert.equal(t.engine.view(t.now()).items[0].slot, 0);
	t.send("StopFailure", { session: "idle1" });
	assert.deepEqual(t.engine.view(t.now()).items.map((i) => i.slot), [0, 1]);
});

const base = { session_id: "s1", cwd: "C:/proj", hook_event_name: "Stop" };

test("tells apart two calls of the same tool without carrying their content", () => {
	const call = (command, name = "PermissionRequest") => summarize({ ...base, hook_event_name: name, tool_name: "Bash", tool_input: { command } }, 1);
	assert.notEqual(call("segredo-1").call, call("segredo-2").call);
	assert.equal(call("segredo-1").call, call("segredo-1", "PostToolUse").call);
	assert.match(call("segredo-1").call, /^[0-9a-f]{12}$/);
	assert.equal(JSON.stringify(call("segredo-1")).includes("segredo"), false);
});

test("questions and plans are matched by name, because the answer changes their input", () => {
	for (const tool_name of ["AskUserQuestion", "ExitPlanMode"]) {
		assert.equal(summarize({ ...base, hook_event_name: "PostToolUse", tool_name, tool_input: { answers: 1 } }, 1).call, "");
	}
});

test("marks the app's internal agents", () => {
	assert.equal(summarize({ ...base, hook_event_name: "SubagentStop", agent_type: "" }, 1).sub, "internal");
	assert.equal(summarize({ ...base, hook_event_name: "SubagentStop", agent_type: "Explore" }, 1).sub, "");
});
