import dgram from "node:dgram";
import http from "node:http";
import net from "node:net";
import { mkdtempSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

export const tempHome = () => mkdtempSync(join(tmpdir(), "argb-"));
export const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

export function freePort() {
	return new Promise((resolve) => {
		const server = net.createServer().listen(0, "127.0.0.1", () => {
			const { port } = server.address();
			server.close(() => resolve(port));
		});
	});
}

// Faz o papel do plugin do SignalRGB: guarda os pacotes recebidos.
export function receiver() {
	return new Promise((resolve) => {
		const packets = [];
		const socket = dgram.createSocket("udp4");
		socket.on("message", (data) => packets.push(data.toString("ascii")));
		socket.bind(0, "127.0.0.1", () => resolve({ port: socket.address().port, packets, close: () => socket.close() }));
	});
}

export function request(port, method, path, { body, headers = {} } = {}) {
	return new Promise((resolve, reject) => {
		const data = body === undefined ? null : typeof body === "string" ? body : JSON.stringify(body);
		const req = http.request({
			host: "127.0.0.1", port, method, path,
			headers: { ...(data === null ? {} : { "content-type": "application/json", "content-length": Buffer.byteLength(data) }), ...headers },
		}, (res) => {
			let text = "";
			res.on("data", (chunk) => { text += chunk; });
			res.on("end", () => {
				let json = null;
				try { json = JSON.parse(text); } catch { /* resposta nao e JSON */ }
				resolve({ status: res.statusCode, text, json });
			});
		});
		req.on("error", reject);
		req.end(data ?? undefined);
	});
}

export async function until(check, timeoutMs = 3000) {
	const end = Date.now() + timeoutMs;
	while (Date.now() < end) {
		const value = await check();
		if (value) { return value; }
		await sleep(30);
	}
	throw new Error("a condicao esperada nao aconteceu a tempo");
}
