import test from "node:test";
import assert from "node:assert/strict";
import { render, encode } from "../plugin/service/frame.mjs";
import { mergeConfig } from "../plugin/service/config.mjs";

const effect = (id, color, extra = {}) => ({ id, name: id, color, color2: null, style: "blink", times: 3, periodMs: 1000, zone: "all", ...extra });
// Brilho geral 100 para as contas ficarem diretas.
const cfg = (extra = {}) => mergeConfig({
	brightness: 100, rules: [],
	effects: [effect("red", "#ff0000"), effect("green", "#00ff00"), effect("soft", "#c86400", { style: "pulse" }),
		effect("two", "#00ff00", { color2: "#0000ff" }), effect("frames", "#ff0000", { zone: "frames" })],
	...extra,
});
const item = (id, since = 0, session = "s1", more = {}) => ({ session, effect: id, since, slot: 0, project: "", ...more });
const view = (...items) => ({ items });

test("with nothing to say there is no overlay", () => {
	assert.equal(render(view(), 0, cfg()), null);
});

test("an effect paints every LED with its colour", () => {
	const leds = render(view(item("red")), 0, cfg());
	assert.equal(leds.length, 20);
	assert.ok(leds.every((c) => c === "ff0000ff"));
});

test("the general brightness scales the colour", () => {
	assert.equal(render(view(item("red")), 0, cfg({ brightness: 50 }))[0], "800000ff");
});

test("blink is dark in the second half of each period", () => {
	const at = (now) => render(view(item("red")), now, cfg())[0];
	assert.deepEqual([at(0), at(750), at(1000)], ["ff0000ff", "000000ff", "ff0000ff"]);
});

test("pulse rises from dim to full and falls back, never off", () => {
	const at = (now) => render(view(item("soft")), now, cfg())[0];
	assert.deepEqual([at(0), at(500), at(1000)], ["321900ff", "c86400ff", "321900ff"]);
});

test("a second colour takes every other turn", () => {
	const at = (now) => render(view(item("two")), now, cfg())[0];
	assert.deepEqual([at(0), at(1000), at(2000)], ["00ff00ff", "0000ffff", "00ff00ff"]);
});

test("a zone limits the LEDs and leaves the rest transparent", () => {
	const leds = render(view(item("frames")), 0, cfg());
	assert.deepEqual(leds.map((c) => c !== "00000000"), Array.from({ length: 20 }, (_, i) => i >= 6 && i < 12));
});

test("the first item is on top, and others show where it does not reach", () => {
	const leds = render(view(item("frames"), item("green", 0, "b")), 0, cfg());
	assert.deepEqual([leds[0], leds[6]], ["00ff00ff", "ff0000ff"]);
});

test("rotate mode shows what just arrived, then takes turns between sessions", () => {
	const config = cfg({ sessions: { mode: "rotate", rotateSec: 4 } });
	const old = view(item("red", 0, "a"), item("green", 0, "b"));
	assert.deepEqual([render(old, 8_000, config)[0], render(old, 12_000, config)[0]], ["ff0000ff", "00ff00ff"]);
	const arrived = view(item("red", 0, "a"), item("green", 12_000, "b"));
	assert.equal(render(arrived, 16_000 - 4000, config)[0], "00ff00ff");
});

test("slices mode gives each session its own pair of LEDs, with its most important effect", () => {
	const config = cfg({ sessions: { mode: "slices" } });
	const leds = render(view(item("red", 0, "a"), item("green", 0, "a"), item("green", 0, "b", { slot: 3 })), 0, config);
	assert.deepEqual([leds[0], leds[6], leds[3], leds[9], leds[1]], ["ff0000ff", "ff0000ff", "00ff00ff", "00ff00ff", "00000000"]);
});

test("when two sessions share a slot the most important one shows", () => {
	const config = cfg({ sessions: { mode: "slices" } });
	assert.equal(render(view(item("red", 0, "a"), item("green", 0, "b")), 0, config)[0], "ff0000ff");
});

test("disabled integration paints nothing", () => {
	assert.equal(render(view(item("red")), 0, cfg({ enabled: false })), null);
});

test("quiet hours paint nothing, also across midnight", () => {
	const config = cfg({ quietHours: ["23:00", "08:00"] });
	const at = (h) => new Date(2026, 10, 27, h, 0).getTime();
	assert.equal(render(view(item("red", at(2))), at(2), config), null);
	assert.notEqual(render(view(item("red", at(12))), at(12), config), null);
});

test("encodes the packet the SignalRGB plugin expects", () => {
	const packet = encode(Array(20).fill("ff1c00ff"), 500);
	assert.match(packet, /^CARG1:500:[0-9a-f]{160}$/);
});
