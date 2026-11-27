// A pagina nunca pode destruir o arquivo do usuario.
import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { startService } from "../plugin/service/server.mjs";
import { tempHome, freePort, receiver, request, until } from "./helpers.mjs";

const ORIGINAL = JSON.stringify({ brightness: 40 });

async function setup(t) {
	const home = tempHome();
	const file = join(home, "config.json");
	writeFileSync(file, ORIGINAL);
	const lights = await receiver();
	const httpPort = await freePort();
	const service = await startService({ home, httpPort, udpPort: lights.port, reloadMs: 100 });
	t.after(async () => { await service.close(); lights.close(); });
	const load = async () => (await request(httpPort, "GET", "/config")).json;
	const save = (body, revision) => request(httpPort, "PUT", "/config", { body, headers: revision ? { "if-match": revision } : {} });
	const read = () => readFileSync(file, "utf8");
	return { file, home, httpPort, lights, load, save, read };
}

test("does not overwrite a file that changed after the page loaded it", async (t) => {
	const s = await setup(t);
	const { revision } = await s.load();
	writeFileSync(s.file, JSON.stringify({ brightness: 7 }));
	assert.equal((await s.save({ brightness: 90 }, revision)).status, 409);
	assert.equal(JSON.parse(s.read()).brightness, 7);
});

test("does not overwrite a file that has an error in it", async (t) => {
	const s = await setup(t);
	writeFileSync(s.file, '{ "brightness": 7, }');
	assert.equal((await s.save({ brightness: 90 })).status, 409);
	assert.equal(s.read(), '{ "brightness": 7, }');
});

test("keeps the previous file and hands back the new revision", async (t) => {
	const s = await setup(t);
	const first = await s.save({ brightness: 90 }, (await s.load()).revision);
	assert.equal(first.status, 200);
	assert.equal(readFileSync(join(s.home, "config.json.bak"), "utf8"), ORIGINAL);
	assert.equal((await s.save({ brightness: 80 }, first.json.revision)).status, 200);
});

test("previews unsaved settings without writing them", async (t) => {
	const s = await setup(t);
	const draft = { id: "novo", name: "Novo", color: "#00ff00", color2: null, style: "blink", times: 1, periodMs: 60000, zone: "all" };
	const preview = (config) => request(s.httpPort, "POST", "/test", { body: { effect: "novo", config } });
	assert.equal((await preview({ brightness: 100, effects: [draft], rules: [] })).status, 204);
	assert.match(await until(() => s.lights.packets[0]), /^CARG1:500:00ff00ff/);
	assert.equal(s.read(), ORIGINAL);
	assert.equal((await preview({ brightness: 900 })).status, 400);
});
