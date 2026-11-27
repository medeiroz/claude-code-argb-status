// Nomes de ferramentas e pastas de projeto que ja passaram por aqui, para a pagina oferecer como opcao.
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname } from "node:path";
import { TOOL_EVENTS } from "./config.mjs";

const LIMITS = { tools: 300, projects: 60 };

export function createSeen(file) {
	let stored = {};
	try { stored = JSON.parse(readFileSync(file, "utf8")); } catch { /* ainda nao ha arquivo, ou esta ilegivel */ }
	const lists = Object.fromEntries(Object.keys(LIMITS).map((name) => [
		name, new Set(Array.isArray(stored?.[name]) ? stored[name].filter((v) => typeof v === "string") : []),
	]));

	function add(name, value) {
		const list = lists[name];
		if (typeof value !== "string" || !value || value.length > 300 || list.has(value)) { return false; }
		list.add(value);
		if (list.size > LIMITS[name]) { list.delete(list.values().next().value); }
		return true;
	}

	return {
		record(event) {
			const tool = TOOL_EVENTS.includes(event.event) && add("tools", event.tool);
			const project = add("projects", event.cwd);
			if (!tool && !project) { return; }
			try {
				mkdirSync(dirname(file), { recursive: true });
				writeFileSync(file, JSON.stringify(Object.fromEntries(Object.entries(lists).map(([name, list]) => [name, [...list]]))));
			} catch { /* sem o arquivo, as opcoes so nao sobrevivem a um reinicio */ }
		},
		lists: () => Object.fromEntries(Object.entries(lists).map(([name, list]) => [name, [...list].sort()])),
	};
}
