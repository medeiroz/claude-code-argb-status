// O plugin roda dentro do SignalRGB; aqui o "device" e o modulo UDP sao simulados.
import test from "node:test";
import assert from "node:assert/strict";
import { mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { pathToFileURL } from "node:url";

const tempHome = () => mkdtempSync(join(tmpdir(), "argb-"));
// The packet the program sends (see `encode` in src/frame.rs).
const encode = (leds, ttl) => `CARG1:${ttl}:${leds.join("")}`;

const source = readFileSync(new URL("../signalrgb/ARGB_Status_Colorful.js", import.meta.url), "utf8")
	.replace('import udp from "@SignalRGB/udp";', "const udp = globalThis.__udp;");
let copies = 0;

async function load({ base = [10, 20, 30], limit = "35", enabled = "true" } = {}) {
	const writes = [];
	const socket = { handlers: {}, on(name, fn) { this.handlers[name] = fn; }, bind(...args) { this.bound = args; }, close() { this.closed = true; } };
	globalThis.__udp = { createSocket: () => socket };
	globalThis.device = {
		setName() {}, createSubdevice() {}, setSubdeviceName() {}, setSubdeviceSize() {}, setSubdeviceLeds() {}, setSubdeviceImageUrl() {}, setFrameRateTarget() {}, log() {},
		subdeviceColor: () => [...base],
		write: (data, length) => writes.push({ data: [...data], length }),
	};
	Object.assign(globalThis, { brightnessLimit: limit, overlayEnabled: enabled, shutdownColor: "#404040" });
	const file = join(tempHome(), `plugin${copies++}.mjs`);
	writeFileSync(file, source);
	const plugin = await import(pathToFileURL(file).href);
	plugin.Initialize();
	const leds = () => {
		writes.length = 0;
		plugin.Render();
		const frame = writes.slice(0, 11).flatMap((w) => w.data.slice(5, 65));
		return { frame, writes, led: (i) => frame.slice((120 + i) * 3, (120 + i) * 3 + 3) };
	};
	const receive = (text, address = "127.0.0.1") => socket.handlers.message({ data: text, address });
	return { plugin, socket, writes, leds, receive };
}

test("sends the whole frame and commits it, with the LEDs at offset 120", async () => {
	const p = await load();
	const { frame, writes, led } = p.leds();
	assert.equal(writes.length, 12);
	assert.ok(writes.every((w) => w.length === 65 && w.data.length === 65));
	assert.deepEqual(writes[11].data.slice(0, 5), [0, 1, 0, 0x88, 0xff]);
	assert.deepEqual(led(0), [10, 20, 30]);
	assert.deepEqual(frame.slice(0, 360).filter(Boolean), []);
});

test("ignores messages that did not come from this computer", async () => {
	const p = await load();
	p.receive(encode(Array(20).fill("ff0000ff"), 500), "192.168.0.50");
	assert.deepEqual(p.leds().led(0), [10, 20, 30]);
});

test("paints the received layer over the effect, keeping transparent LEDs", async () => {
	const p = await load();
	p.receive(encode(["ff1c00ff", ...Array(19).fill("00000000")], 500));
	const { led } = p.leds();
	assert.deepEqual(led(0), [255, 28, 0]);
	assert.deepEqual(led(1), [10, 20, 30]);
});

test("the effect returns by itself when the messages stop", async (t) => {
	const p = await load();
	t.mock.timers.enable({ apis: ["Date"], now: 1000 });
	p.receive(encode(Array(20).fill("ff0000ff"), 500));
	t.mock.timers.setTime(1400);
	assert.deepEqual(p.leds().led(5), [255, 0, 0]);
	t.mock.timers.setTime(1501);
	assert.deepEqual(p.leds().led(5), [10, 20, 30]);
});

test("a huge lifetime is cut short", async (t) => {
	const p = await load();
	t.mock.timers.enable({ apis: ["Date"], now: 1000 });
	p.receive(encode(Array(20).fill("ff0000ff"), 99999));
	t.mock.timers.setTime(3001);
	assert.deepEqual(p.leds().led(0), [10, 20, 30]);
});

test("ignores anything that is not a layer message", async () => {
	const p = await load();
	for (const junk of ["", "CARG1:500:zz", "outra coisa", encode(Array(19).fill("ff0000ff"), 500)]) { p.receive(junk); }
	assert.deepEqual(p.leds().led(0), [10, 20, 30]);
});

test("the switch in SignalRGB turns the layer off", async () => {
	const p = await load({ enabled: "false" });
	p.receive(encode(Array(20).fill("ff0000ff"), 500));
	assert.deepEqual(p.leds().led(0), [10, 20, 30]);
});

test("dims a frame that asks for too much power", async () => {
	const p = await load({ base: [255, 255, 255] });
	const [r] = p.leds().led(0);
	assert.equal(r, Math.floor(255 * 0.35));
});

test("leaves a frame within the power limit untouched", async () => {
	const p = await load({ base: [255, 0, 0] });
	assert.deepEqual(p.leds().led(0), [255, 0, 0]);
});

test("on shutdown it closes the socket and sets the shutdown colour", async () => {
	const p = await load();
	p.writes.length = 0;
	p.plugin.Shutdown();
	assert.equal(p.socket.closed, true);
	assert.deepEqual(p.writes[6].data.slice(5, 8), [64, 64, 64]);
});
