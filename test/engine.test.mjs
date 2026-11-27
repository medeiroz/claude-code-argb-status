import test from "node:test";
import assert from "node:assert/strict";
import { createEngine } from "../plugin/service/engine.mjs";
import { mergeConfig, DEFAULTS } from "../plugin/service/config.mjs";

const length = (id) => { const e = DEFAULTS.effects.find((x) => x.id === id); return e.times * e.periodMs; };
const effect = (id) => ({ id, name: id, color: "#112233", color2: null, style: "pulse", times: 2, periodMs: 700, zone: "all" });
const rule = (id, event, effectId, extra = {}) => ({ id, event, tools: [], kinds: [], effect: effectId, repeatSec: 0, ...extra });

function setup(overrides = {}) {
	const config = mergeConfig(overrides);
	const engine = createEngine(() => config);
	let now = 1000;
	const send = (event, extra = {}) => {
		now += 10;
		engine.handle({ event, session: "s1", agent: "", tool: "", sub: "", call: "", cwd: "C:/a", ts: now, ...extra }, now);
		return now;
	};
	const shown = (at = now) => engine.view(at).items.map((i) => `${i.session}:${i.effect}`);
	return { engine, send, shown, now: () => now };
}

test("a permission request asks for attention", () => {
	const t = setup();
	t.send("PermissionRequest", { tool: "Bash" });
	assert.deepEqual(t.shown(), ["s1:attention"]);
});

test("a question and a plan approval ask for attention", () => {
	for (const tool of ["AskUserQuestion", "ExitPlanMode"]) {
		const t = setup();
		t.send("PreToolUse", { tool });
		assert.deepEqual(t.shown(), ["s1:attention"], tool);
	}
});

test("other tools starting light nothing by default", () => {
	const t = setup();
	t.send("PreToolUse", { tool: "Read" });
	assert.deepEqual(t.shown(), []);
});

test("the attention stops by itself even without an answer", () => {
	const t = setup();
	const at = t.send("PermissionRequest", { tool: "Bash" });
	assert.deepEqual(t.shown(at + length("attention")), ["s1:attention"]);
	assert.deepEqual(t.shown(at + length("attention") + 1), []);
});

test("answering ends the attention at once", () => {
	const t = setup();
	t.send("PermissionRequest", { tool: "Bash" });
	t.send("PostToolUse", { tool: "Bash" });
	assert.deepEqual(t.shown(), []);
});

test("another tool finishing in parallel keeps the attention", () => {
	const t = setup();
	t.send("PermissionRequest", { tool: "Bash" });
	t.send("PostToolUse", { tool: "Read" });
	assert.deepEqual(t.shown(), ["s1:attention"]);
});

test("the end of the tool batch ends every wait of that agent only", () => {
	const t = setup();
	t.send("PermissionRequest", { tool: "Bash" });
	t.send("PostToolBatch", { agent: "sub1" });
	assert.deepEqual(t.shown(), ["s1:attention"]);
	t.send("PostToolBatch");
	assert.deepEqual(t.shown(), []);
});

test("a permission notification is cleared by any finished tool of that agent", () => {
	const t = setup();
	t.send("Notification", { sub: "permission_prompt" });
	assert.deepEqual(t.shown(), ["s1:attention"]);
	t.send("PostToolUse", { tool: "Bash" });
	assert.deepEqual(t.shown(), []);
});

test("the late permission notification does not start the attention over", () => {
	const t = setup();
	const at = t.send("PermissionRequest", { tool: "Bash" });
	t.engine.handle({ event: "Notification", session: "s1", agent: "", tool: "", sub: "permission_prompt", call: "", cwd: "", ts: at + 6000 }, at + 6000);
	assert.deepEqual(t.shown(at + length("attention") + 1), []);
});

test("the idle notification is off by default", () => {
	const t = setup();
	t.send("Notification", { sub: "idle_prompt" });
	assert.deepEqual(t.shown(), []);
});

test("an elicitation ends with its result", () => {
	const t = setup();
	t.send("Elicitation", { tool: "notion" });
	assert.deepEqual(t.shown(), ["s1:attention"]);
	t.send("ElicitationResult", { tool: "notion" });
	assert.deepEqual(t.shown(), []);
});

test("Stop pulses green and gives the effect back", () => {
	const t = setup();
	t.send("PermissionRequest", { tool: "Bash" });
	const at = t.send("Stop");
	assert.deepEqual(t.shown(at), ["s1:done"]);
	assert.deepEqual(t.shown(at + length("done") + 1), []);
});

test("Stop with background work has its own effect", () => {
	const t = setup();
	t.send("Stop", { sub: "background" });
	assert.deepEqual(t.shown(), ["s1:background"]);
});

test("API failures and the usage limit have their own effects, both temporary", () => {
	for (const [sub, id] of [["server_error", "error"], ["rate_limit", "limit"]]) {
		const t = setup();
		const at = t.send("StopFailure", { sub });
		assert.deepEqual(t.shown(at), [`s1:${id}`]);
		assert.deepEqual(t.shown(at + length(id) + 1), []);
	}
});

test("a new message clears the outcome", () => {
	const t = setup();
	t.send("StopFailure");
	t.send("UserPromptSubmit");
	assert.deepEqual(t.shown(), []);
});

test("subagents, tasks and steps pulse, below the attention", () => {
	for (const [event, extra] of [["SubagentStop", { agent: "x" }], ["TaskCompleted", {}], ["PostToolUse", { sub: "step", tool: "mcp__ccd_turn__update_plan" }]]) {
		const t = setup();
		t.send("PermissionRequest", { tool: "Bash" });
		t.send(event, extra);
		assert.deepEqual(t.shown(), ["s1:attention", "s1:step"], event);
	}
});

test("the order of the effects is the priority", () => {
	const t = setup({ effects: [...DEFAULTS.effects].reverse() });
	t.send("PermissionRequest", { tool: "Bash" });
	t.send("TaskCompleted");
	assert.deepEqual(t.shown(), ["s1:step", "s1:attention"]);
});

test("a rule can pick the tools", () => {
	const t = setup({ effects: [effect("a")], rules: [rule("r", "PostToolUse", "a", { tools: ["Bash", "mcp__notion__*"] })] });
	for (const [tool, lights] of [["Read", false], ["Bash", true], ["mcp__notion__search", true], ["mcp__gmail__send", false]]) {
		t.engine.handle({ event: "SessionEnd", session: tool, agent: "", tool: "", sub: "", call: "", cwd: "", ts: 1 }, 1);
		const at = t.send("PostToolUse", { session: `s-${tool}`, tool });
		assert.equal(t.shown(at).includes(`s-${tool}:a`), lights, tool);
	}
});

test("the most specific rule wins, whatever the order", () => {
	const t = setup({
		effects: [effect("any"), effect("prefix"), effect("exact")],
		rules: [
			rule("1", "PostToolUse", "any"),
			rule("2", "PostToolUse", "prefix", { tools: ["Ba*"] }),
			rule("3", "PostToolUse", "exact", { tools: ["Bash"] }),
		],
	});
	t.send("PostToolUse", { session: "a", tool: "Bash" });
	t.send("PostToolUse", { session: "b", tool: "Bat" });
	t.send("PostToolUse", { session: "c", tool: "Read" });
	assert.deepEqual(t.shown().sort(), ["a:exact", "b:prefix", "c:any"]);
});

test("a rule can pick the kind, and no kind means normal", () => {
	const t = setup({ effects: [effect("a")], rules: [rule("r", "Stop", "a", { kinds: ["normal"] })] });
	t.send("Stop", { session: "bg", sub: "background" });
	t.send("Stop", { session: "ok" });
	assert.deepEqual(t.shown(), ["ok:a"]);
});

test("a rule on a tool starting is not cut short by a quick tool", () => {
	const t = setup({ effects: [effect("a")], rules: [rule("r", "PreToolUse", "a", { tools: ["Bash"] })] });
	t.send("PreToolUse", { tool: "Bash", call: "c1" });
	t.send("PostToolUse", { tool: "Bash", call: "c1" });
	assert.deepEqual(t.shown(), ["s1:a"]);
});

test("repeating on a tool lasts while the tool runs", () => {
	const t = setup({ effects: [effect("a")], rules: [rule("r", "PreToolUse", "a", { repeatSec: 60 })] });
	const at = t.send("PreToolUse", { tool: "Bash", call: "c1" });
	assert.deepEqual(t.shown(at + 30_000), ["s1:a"]);
	assert.deepEqual(t.shown(at + 60_001), []);
	t.send("PostToolUse", { tool: "Bash", call: "c1" });
	assert.deepEqual(t.shown(), []);
});

test("repeating on a message lasts while Claude works", () => {
	for (const end of ["Stop", "StopFailure"]) {
		const t = setup({ effects: [effect("w")], rules: [rule("r", "UserPromptSubmit", "w", { repeatSec: 600 })] });
		const at = t.send("UserPromptSubmit");
		assert.deepEqual(t.shown(at + 300_000), ["s1:w"]);
		t.send(end);
		assert.deepEqual(t.shown(), [], end);
	}
});

test("repeating on a subagent lasts while it runs", () => {
	const t = setup({ effects: [effect("w")], rules: [rule("r", "SubagentStart", "w", { repeatSec: 600 })] });
	t.send("SubagentStart", { agent: "x" });
	assert.deepEqual(t.shown(), ["s1:w"]);
	t.send("SubagentStop", { agent: "x" });
	assert.deepEqual(t.shown(), []);
});

test("the same event again does not restart an effect still playing", () => {
	const t = setup();
	const at = t.send("TaskCompleted");
	t.send("TaskCompleted");
	assert.equal(t.engine.view(t.now()).items[0].since, at);
});

test("compacting repeats while it runs and then returns", () => {
	const t = setup();
	const at = t.send("PreCompact");
	assert.deepEqual(t.shown(at + 120_000), ["s1:compacting"]);
	t.send("PostCompact");
	assert.deepEqual(t.shown(), []);
});

test("closing the session removes its effects", () => {
	const t = setup();
	t.send("StopFailure");
	t.send("SessionEnd");
	assert.deepEqual(t.shown(), []);
});

test("answering one session leaves the others asking", () => {
	const t = setup();
	t.send("PermissionRequest", { session: "a", tool: "Bash" });
	t.send("PermissionRequest", { session: "b", tool: "Bash" });
	t.send("UserPromptSubmit", { session: "a" });
	assert.deepEqual(t.shown(), ["b:attention"]);
});

test("without a rule an event lights nothing but still clears", () => {
	const t = setup({ rules: DEFAULTS.rules.filter((r) => r.event !== "PermissionRequest") });
	t.send("PermissionRequest", { tool: "Bash" });
	assert.deepEqual(t.shown(), []);
	t.send("Stop");
	assert.deepEqual(t.shown(), ["s1:done"]);
});

test("a muted project stays dark", () => {
	const t = setup({ projects: { "C:\\segredo": { mute: true } } });
	t.send("PermissionRequest", { tool: "Bash", cwd: "c:/Segredo/sub" });
	t.send("SubagentStop", { cwd: "c:/Segredo/sub", agent: "x" });
	assert.deepEqual(t.shown(), []);
});

test("sessions silent for too long are forgotten", () => {
	const t = setup();
	const at = t.send("SessionStart");
	assert.equal(t.engine.sessions(at).length, 1);
	assert.equal(t.engine.sessions(at + 61 * 60_000).length, 0);
});
