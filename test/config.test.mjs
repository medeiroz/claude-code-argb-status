import test from "node:test";
import assert from "node:assert/strict";
import { mkdtempSync, writeFileSync, readFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { mergeConfig, validateConfig, loadConfig, saveConfig, DEFAULTS } from "../plugin/service/config.mjs";

const temp = () => join(mkdtempSync(join(tmpdir(), "argb-")), "config.json");
const effect = (extra = {}) => ({ id: "x", name: "X", color: "#112233", color2: null, style: "pulse", times: 2, periodMs: 700, zone: "all", ...extra });
const rule = (extra = {}) => ({ id: "r", event: "Stop", tools: [], kinds: [], effect: "x", repeatSec: 0, ...extra });
const errorsOf = (user) => validateConfig(mergeConfig(user));

test("a partial setting keeps every other default", () => {
	const config = mergeConfig({ sessions: { mode: "rotate" } });
	assert.equal(config.sessions.rotateSec, DEFAULTS.sessions.rotateSec);
	assert.deepEqual(config.effects, DEFAULTS.effects);
});

test("a list from the file replaces the default list, so items can be removed", () => {
	const config = mergeConfig({ effects: [effect()], rules: [rule()] });
	assert.deepEqual([config.effects.map((e) => e.id), config.rules.map((r) => r.id)], [["x"], ["r"]]);
});

test("merging never changes the defaults", () => {
	mergeConfig({}).effects[0].color = "#000000";
	assert.equal(DEFAULTS.effects[0].color, "#ff1c00");
});

test("the defaults are valid", () => {
	assert.deepEqual(validateConfig(mergeConfig({})), []);
});

test("every default effect pulses a limited number of times", () => {
	for (const e of DEFAULTS.effects) {
		assert.equal(e.style, "pulse", e.id);
		assert.ok(e.times * e.periodMs <= 15_000, e.id);
	}
});

test("only the compaction repeats by default, and for at most three minutes", () => {
	assert.deepEqual(DEFAULTS.rules.filter((r) => r.repeatSec > 0).map((r) => [r.event, r.repeatSec]), [["PreCompact", 180]]);
});

test("explains each invalid general setting", () => {
	const errors = errorsOf({ brightness: 500, sessions: { mode: "sorteio" }, quietHours: ["25:00", "x"] });
	for (const word of ["brightness", "sessions.mode", "quietHours"]) {
		assert.ok(errors.some((e) => e.includes(word)), `${word} em ${errors.join(" | ")}`);
	}
});

test("explains each invalid effect field", () => {
	const bad = { name: "", color: "verde", color2: "azul", style: "gira", times: 0, periodMs: 5, zone: "teto" };
	for (const [field, value] of Object.entries(bad)) {
		const errors = errorsOf({ effects: [effect({ [field]: value })], rules: [] });
		assert.equal(errors.length, 1, `${field}: ${errors.join(" | ")}`);
		assert.match(errors[0], new RegExp(field));
	}
});

test("explains each invalid rule field", () => {
	const cases = [
		[{ event: "Nada" }, /event/], [{ effect: "sumiu" }, /sumiu/], [{ tools: "Bash" }, /tools/],
		[{ event: "PostToolUse", tools: ["a*b"] }, /tools/], [{ tools: ["Bash"] }, /tools/], [{ kinds: [1] }, /kinds/],
		[{ repeatSec: -1 }, /repeatSec/], [{ event: "Stop", repeatSec: 10 }, /repeatSec/],
	];
	for (const [extra, expected] of cases) {
		const errors = errorsOf({ effects: [effect()], rules: [rule(extra)] });
		assert.equal(errors.length, 1, `${JSON.stringify(extra)}: ${errors.join(" | ")}`);
		assert.match(errors[0], expected);
	}
});

test("refuses repeated ids and things that are not lists", () => {
	assert.match(errorsOf({ effects: [effect(), effect()], rules: [] })[0], /repetido/);
	assert.match(errorsOf({ effects: [effect()], rules: [rule(), rule()] })[0], /repetido/);
	assert.ok(errorsOf({ effects: {}, rules: [] }).some((e) => e.includes("effects")));
	assert.ok(errorsOf({ rules: [null] }).some((e) => e.includes("rules")));
});

test("says so when the file still has the old format", () => {
	assert.match(errorsOf({ signals: { done: { color: "#000000" } } })[0], /formato antigo/);
});

test("a project can only be muted", () => {
	assert.deepEqual(errorsOf({ projects: { "C:/a": { mute: true } } }), []);
	assert.match(errorsOf({ projects: { "C:/a": { mute: "sim" } } })[0], /projects/);
});

test("without a file it uses the defaults", () => {
	const { config, errors } = loadConfig(temp());
	assert.deepEqual(errors, []);
	assert.deepEqual(config.rules, DEFAULTS.rules);
});

test("a broken file falls back to the defaults and says why", () => {
	const file = temp();
	writeFileSync(file, "{ isto nao e json");
	const { config, errors } = loadConfig(file);
	assert.deepEqual(config.rules, DEFAULTS.rules);
	assert.equal(errors.length, 1);
});

test("stores only what differs from the defaults, so new defaults still apply", () => {
	const file = temp();
	const whole = mergeConfig({ brightness: 20, sessions: { mode: "slices" } });
	assert.deepEqual(saveConfig(file, whole), []);
	assert.deepEqual(JSON.parse(readFileSync(file, "utf8")), { brightness: 20, sessions: { mode: "slices" } });
});

test("a changed list is stored whole", () => {
	const file = temp();
	const whole = mergeConfig({});
	whole.rules = whole.rules.slice(1);
	assert.deepEqual(saveConfig(file, whole), []);
	assert.deepEqual(JSON.parse(readFileSync(file, "utf8")), { rules: whole.rules });
});

test("saves only a valid configuration", () => {
	const file = temp();
	assert.deepEqual(saveConfig(file, { brightness: 20 }), []);
	assert.equal(saveConfig(file, { brightness: -1 }).length, 1);
	assert.equal(JSON.parse(readFileSync(file, "utf8")).brightness, 20);
});
