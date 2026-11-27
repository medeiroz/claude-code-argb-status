// Configuracao: um arquivo JSON do usuario por cima destes padroes.
import { existsSync, mkdirSync, readFileSync, renameSync, writeFileSync } from "node:fs";
import { dirname } from "node:path";

export const STYLES = ["pulse", "blink"];
export const SESSION_MODES = ["priority", "rotate", "slices"];

// Os hooks registrados em hooks.json.
export const EVENTS = [
	"PreToolUse", "PostToolUse", "PostToolUseFailure", "PostToolBatch", "PermissionRequest", "PermissionDenied",
	"Elicitation", "ElicitationResult", "Notification", "UserPromptSubmit", "UserPromptExpansion", "Stop", "StopFailure",
	"SubagentStart", "SubagentStop", "TaskCreated", "TaskCompleted", "TeammateIdle", "PreCompact", "PostCompact",
	"SessionStart", "SessionEnd", "InstructionsLoaded", "ConfigChange", "CwdChanged", "DirectoryAdded", "PostModelSwitch",
];
// Aceitam filtro por ferramenta.
export const TOOL_EVENTS = ["PreToolUse", "PostToolUse", "PostToolUseFailure", "PermissionRequest", "PermissionDenied"];
// Tem um fim reconhecivel, entao o efeito pode repetir enquanto a situacao durar.
export const REPEATABLE = ["PreToolUse", "PermissionRequest", "Elicitation", "Notification", "UserPromptSubmit", "SubagentStart", "PreCompact"];

const effect = (id, name, color, times, periodMs, color2 = null) => ({
	id, name, color, color2, style: "pulse", times, periodMs, zone: "all",
});
const rule = (id, event, effectId, extra = {}) => ({ id, event, tools: [], kinds: [], effect: effectId, repeatSec: 0, ...extra });

export const DEFAULTS = Object.freeze({
	enabled: true,
	brightness: 35,
	quietHours: null,
	sessions: { mode: "priority", rotateSec: 4, expireMinutes: 60 },
	zones: {
		all: [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19],
		rings: [0, 1, 2, 3, 4, 5],
		frames: [6, 7, 8, 9, 10, 11],
		rear: [12, 13, 14, 15],
	},
	// A ordem e a prioridade: quando dois efeitos coincidem, vence o de cima.
	effects: [
		effect("attention", "Atenção", "#ff1c00", 8, 1500),
		effect("error", "Erro", "#ff0000", 5, 700),
		effect("limit", "Limite de uso", "#a000ff", 5, 1500),
		effect("background", "Pronto, mas segue", "#00ff00", 4, 700, "#0030ff"),
		effect("done", "Pronto", "#00ff00", 3, 700),
		effect("step", "Etapa", "#0030ff", 3, 700),
		effect("compacting", "Resumindo", "#6000a0", 3, 2400),
	],
	rules: [
		rule("question", "PreToolUse", "attention", { tools: ["AskUserQuestion", "ExitPlanMode"] }),
		rule("permission", "PermissionRequest", "attention"),
		rule("elicitation", "Elicitation", "attention"),
		rule("notice", "Notification", "attention", { kinds: ["permission_prompt", "elicitation_dialog", "elicitation_url_dialog", "agent_needs_input"] }),
		rule("stop", "Stop", "done", { kinds: ["normal"] }),
		rule("stop-background", "Stop", "background", { kinds: ["background"] }),
		rule("subagent", "SubagentStop", "step", { kinds: ["normal"] }),
		rule("task", "TaskCompleted", "step"),
		rule("step", "PostToolUse", "step", { kinds: ["step"] }),
		rule("agent-done", "Notification", "step", { kinds: ["agent_completed"] }),
		rule("error", "StopFailure", "error"),
		rule("limit", "StopFailure", "limit", { kinds: ["rate_limit"] }),
		rule("compact", "PreCompact", "compacting", { repeatSec: 180 }),
	],
	// "C:/caminho": { "mute": true }
	projects: {},
});

const isObject = (v) => v !== null && typeof v === "object" && !Array.isArray(v);

// Objetos se somam; listas e valores do arquivo substituem os do padrao.
function merge(base, extra) {
	if (!isObject(base) || !isObject(extra)) {
		return structuredClone(extra === undefined ? base : extra);
	}
	const out = {};
	for (const key of new Set([...Object.keys(base), ...Object.keys(extra)])) {
		out[key] = merge(base[key], extra[key]);
	}
	return out;
}

export function mergeConfig(user) {
	return merge(DEFAULTS, isObject(user) ? user : {});
}

export function validateConfig(config) {
	const errors = [];
	const color = (v) => typeof v === "string" && /^#[0-9a-f]{6}$/i.test(v);
	const within = (v, min, max) => Number.isFinite(v) && v >= min && v <= max;
	const count = (v, min, max) => Number.isInteger(v) && within(v, min, max);
	const text = (v) => typeof v === "string" && v.trim() !== "";
	const need = (ok, message) => { if (!ok) { errors.push(message); } };
	// Confere uma lista de itens com id unico e devolve os ids.
	const list = (name, items, check) => {
		const ids = new Set();
		need(Array.isArray(items), `${name} deve ser uma lista`);
		for (const [index, item] of (Array.isArray(items) ? items : []).entries()) {
			if (!isObject(item) || !text(item.id)) {
				errors.push(`${name}[${index}] precisa ser um objeto com id`);
				continue;
			}
			need(!ids.has(item.id), `${name}: id "${item.id}" repetido`);
			ids.add(item.id);
			check(item, `${name}.${item.id}`);
		}
		return ids;
	};

	if (config.signals !== undefined || config.events !== undefined) {
		return ['"signals" e "events" sao do formato antigo; use "effects" e "rules"'];
	}
	need(typeof config.enabled === "boolean", "enabled deve ser true ou false");
	need(within(config.brightness, 0, 100), "brightness deve ficar entre 0 e 100");
	if (config.quietHours !== null) {
		const hour = /^([01]\d|2[0-3]):[0-5]\d$/;
		need(Array.isArray(config.quietHours) && config.quietHours.length === 2 && config.quietHours.every((h) => hour.test(h)),
			'quietHours deve ser null ou ["HH:MM", "HH:MM"]');
	}
	need(SESSION_MODES.includes(config.sessions?.mode), `sessions.mode deve ser ${SESSION_MODES.join(", ")}`);
	need(within(config.sessions?.rotateSec, 1, 600), "sessions.rotateSec deve ficar entre 1 e 600");
	need(within(config.sessions?.expireMinutes, 1, 1440), "sessions.expireMinutes deve ficar entre 1 e 1440");
	for (const [name, leds] of Object.entries(config.zones ?? {})) {
		need(Array.isArray(leds) && leds.every((i) => Number.isInteger(i) && i >= 0 && i < 20), `zones.${name}: LEDs de 0 a 19`);
	}

	const effects = list("effects", config.effects, (e, at) => {
		need(text(e.name), `${at}.name nao pode ficar vazio`);
		need(color(e.color), `${at}.color deve ser #rrggbb`);
		need(e.color2 === null || e.color2 === undefined || color(e.color2), `${at}.color2 deve ser #rrggbb ou null`);
		need(STYLES.includes(e.style), `${at}.style deve ser ${STYLES.join(", ")}`);
		need(count(e.times, 1, 100), `${at}.times deve ser um inteiro entre 1 e 100`);
		need(within(e.periodMs, 100, 60000), `${at}.periodMs deve ficar entre 100 e 60000`);
		need(Boolean(config.zones?.[e.zone]), `${at}.zone desconhecida`);
	});

	list("rules", config.rules, (r, at) => {
		need(EVENTS.includes(r.event), `${at}.event desconhecido: "${r.event}"`);
		need(effects.has(r.effect), `${at}.effect: efeito "${r.effect}" nao existe`);
		const tools = Array.isArray(r.tools) && r.tools.every((t) => text(t) && !t.slice(0, -1).includes("*"));
		need(tools, `${at}.tools deve ser uma lista de nomes (* so no fim)`);
		need(!tools || r.tools.length === 0 || TOOL_EVENTS.includes(r.event), `${at}.tools: ${r.event} nao tem ferramenta`);
		need(Array.isArray(r.kinds) && r.kinds.every(text), `${at}.kinds deve ser uma lista de textos`);
		need(within(r.repeatSec, 0, 3600), `${at}.repeatSec deve ficar entre 0 e 3600`);
		need(!(r.repeatSec > 0) || REPEATABLE.includes(r.event), `${at}.repeatSec: ${r.event} nao tem fim para repetir ate la`);
	});

	for (const [path, project] of Object.entries(config.projects ?? {})) {
		need(isObject(project) && typeof (project.mute ?? false) === "boolean", `projects.${path}: use {"mute": true}`);
	}
	return errors;
}

export function loadConfig(file) {
	if (!existsSync(file)) {
		return { config: mergeConfig({}), errors: [] };
	}
	try {
		const config = mergeConfig(JSON.parse(readFileSync(file, "utf8").replace(/^\uFEFF/, "")));
		const errors = validateConfig(config);
		return errors.length ? { config: mergeConfig({}), errors } : { config, errors };
	} catch (error) {
		return { config: mergeConfig({}), errors: [`config.json ilegivel: ${error.message}`] };
	}
}

// So o que difere dos padroes; assim um padrao novo continua valendo para quem nunca o mudou.
function difference(value, base) {
	if (!isObject(value) || !isObject(base)) {
		return JSON.stringify(value) === JSON.stringify(base) ? undefined : value;
	}
	const changed = Object.entries(value)
		.map(([key, item]) => [key, difference(item, base[key])])
		.filter(([, item]) => item !== undefined);
	return changed.length ? Object.fromEntries(changed) : undefined;
}

export function saveConfig(file, user) {
	const config = mergeConfig(user);
	const errors = validateConfig(config);
	if (errors.length === 0) {
		mkdirSync(dirname(file), { recursive: true });
		writeFileSync(`${file}.tmp`, `${JSON.stringify(difference(config, DEFAULTS) ?? {}, null, 2)}\n`);
		renameSync(`${file}.tmp`, file);
	}
	return errors;
}
