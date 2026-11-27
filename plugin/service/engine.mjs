// Efeitos em andamento em cada sessao do Claude Code. Sem E/S: recebe eventos e o relogio.
// Os hooks sao assincronos: um evento pode chegar fora de ordem, por isso tudo compara o horario (ts).
import { projectRule } from "./projects.mjs";
import { findRule } from "./rules.mjs";

const QUESTION_TOOLS = new Set(["AskUserQuestion", "ExitPlanMode"]);
// Avisos que repetem um pedido ja anunciado por outro hook.
const REMINDERS = new Set(["permission_prompt", "elicitation_dialog", "elicitation_url_dialog"]);
const WAITING_NOTICES = new Set([...REMINDERS, "agent_needs_input"]);
const OUTCOME_EVENTS = new Set(["Stop", "StopFailure"]);
const SLOTS = 6;
const NOTIFY_DELAY_MS = 6000;   // o aviso "permission_prompt" chega cerca de 6 s depois do pedido
const ENDED_MEMORY_MS = 60 * 60_000;

// O Claude esta parado esperando a pessoa.
function isWait(ev) {
	if (ev.event === "PermissionRequest" || ev.event === "Elicitation") { return true; }
	if (ev.event === "PreToolUse") { return QUESTION_TOOLS.has(ev.tool); }
	return ev.event === "Notification" && WAITING_NOTICES.has(ev.sub);
}

// A chave diz o que encerra o efeito. As que comecam pelo agente ("" = conversa principal) saem por agente.
function keyFor(ev, rule, ends) {
	if (OUTCOME_EVENTS.has(ev.event)) { return "outcome"; }
	if (ev.event === "PreCompact") { return "compact"; }
	if (!ends) { return `flash|${rule.id}`; }
	switch (ev.event) {
		case "Elicitation": return `${ev.agent}|elicitation|${ev.tool}`;
		case "Notification": return `${ev.agent}|notify`;
		case "UserPromptSubmit": return "work";
		case "SubagentStart": return `${ev.agent}|run`;
		default: return `${ev.agent}|tool|${ev.tool}|${ev.call ?? ""}`;
	}
}

export function createEngine(getConfig) {
	const sessions = new Map();
	const ended = new Map();

	function sessionFor(id) {
		let session = sessions.get(id);
		if (!session) {
			session = { id, slot: null, cwd: "", lastSeen: 0, promptAt: -Infinity, notifyClearedAt: -Infinity, live: new Map(), cleared: new Map() };
			sessions.set(id, session);
		}
		return session;
	}

	// Encerra o que depende de uma situacao que acabou e anota quando, para ignorar um inicio atrasado.
	function end(session, prefix, ts) {
		session.cleared.set(prefix, Math.max(ts, session.cleared.get(prefix) ?? -Infinity));
		for (const [key, entry] of session.live) {
			if (entry.ends && key.startsWith(prefix) && entry.ts <= ts) { session.live.delete(key); }
		}
	}

	// O aviso de permissao nao diz qual ferramenta: so sai quando nao resta nenhuma espera identificada.
	function endOrphanNotices(session, ts) {
		const waits = [...session.live].filter(([, entry]) => entry.wait);
		if (waits.some(([key]) => !key.endsWith("|notify"))) { return; }
		session.notifyClearedAt = Math.max(ts, session.notifyClearedAt);
		for (const [key, entry] of waits) {
			if (entry.ts <= ts) { session.live.delete(key); }
		}
	}

	function alreadyEnded(session, ev, key) {
		const asked = ev.event === "Notification" && ev.sub === "permission_prompt" ? ev.ts - NOTIFY_DELAY_MS : ev.ts;
		if (ev.event === "Notification" && asked < session.notifyClearedAt) { return true; }
		return [...session.cleared].some(([prefix, at]) => key.startsWith(prefix) && asked < at);
	}

	function dropOutcome(session, ts) {
		if (session.live.get("outcome")?.ts <= ts) { session.live.delete("outcome"); }
	}

	function applyEnding(session, ev) {
		switch (ev.event) {
			case "PostToolUse":
			case "PostToolUseFailure":
			case "PermissionDenied":
				end(session, `${ev.agent}|tool|${ev.tool}|${ev.call ?? ""}`, ev.ts);
				endOrphanNotices(session, ev.ts);
				break;
			case "PostToolBatch":
			case "SubagentStop":
				end(session, `${ev.agent}|`, ev.ts);
				endOrphanNotices(session, ev.ts);
				break;
			case "ElicitationResult":
				end(session, `${ev.agent}|elicitation|${ev.tool}`, ev.ts);
				endOrphanNotices(session, ev.ts);
				break;
			case "UserPromptSubmit":
				// Subagentes em segundo plano continuam esperando: so a conversa principal e limpa.
				session.promptAt = Math.max(ev.ts, session.promptAt);
				for (const prefix of ["|", "work", "compact"]) { end(session, prefix, ev.ts); }
				dropOutcome(session, ev.ts);
				break;
			case "Stop":
				// Com tarefa em segundo plano, os subagentes seguem como estavam.
				for (const prefix of ev.sub === "background" ? ["|", "work", "compact"] : [""]) { end(session, prefix, ev.ts); }
				break;
			case "StopFailure":
				for (const prefix of ["|", "work", "compact"]) { end(session, prefix, ev.ts); }
				break;
			case "PreCompact":
				// O /compact nao conta como mensagem: o resultado anterior sai para a compactacao aparecer.
				if (ev.agent === "") { dropOutcome(session, ev.ts); }
				break;
			case "SessionStart":
			case "PostCompact":
				end(session, "compact", ev.ts);
				break;
		}
	}

	function applyRule(session, ev, now) {
		const config = getConfig();
		const rule = findRule(config.rules, ev);
		const effect = rule && config.effects.find((e) => e.id === rule.effect);
		if (!effect || projectRule(config, ev.cwd)?.mute) { return; }
		const repeat = rule.repeatSec > 0;
		const wait = isWait(ev);
		// So efeitos de espera, de compactacao ou que repetem sao interrompidos quando a situacao acaba.
		const ends = wait || repeat || ev.event === "PreCompact";
		const key = keyFor(ev, rule, ends);
		if (ends && alreadyEnded(session, ev, key)) { return; }
		// O lembrete de um pedido ainda aberto nao o faz comecar de novo.
		if (ev.event === "Notification" && REMINDERS.has(ev.sub) &&
			[...session.live].some(([other, entry]) => entry.wait && !other.endsWith("|notify"))) { return; }
		const playing = session.live.get(key);
		if (playing && playing.effect === effect.id && now < playing.until && !OUTCOME_EVENTS.has(ev.event)) { return; }
		const duration = repeat ? rule.repeatSec * 1000 : effect.times * effect.periodMs;
		session.live.set(key, { effect: effect.id, since: now, until: now + duration, ts: ev.ts, wait, ends });
	}

	// Efeitos ainda tocando numa sessao. Uma espera vencida continua guardada ate ser respondida.
	const playing = (session, now) => [...session.live.values()].filter((entry) => now <= entry.until);

	// Ordem de importancia: posicao do efeito na lista; entre iguais, o mais recente.
	function ranked(items) {
		const rank = new Map(getConfig().effects.map((effect, index) => [effect.id, index]));
		return items.filter((item) => rank.has(item.effect))
			.sort((a, b) => rank.get(a.effect) - rank.get(b.effect) || b.since - a.since);
	}

	function forgetSilent(now) {
		const limit = getConfig().sessions.expireMinutes * 60_000;
		for (const [id, session] of sessions) {
			for (const [key, entry] of session.live) {
				if (!entry.wait && now > entry.until) { session.live.delete(key); }
			}
			if (now - session.lastSeen > limit && playing(session, now).length === 0) { sessions.delete(id); }
		}
		for (const [id, at] of ended) {
			if (now - at > ENDED_MEMORY_MS) { ended.delete(id); }
		}
	}

	// So quem tem algo a mostrar ocupa um ponto do anel; quem ja tinha o mantem.
	function assignSlots(active) {
		for (const session of sessions.values()) {
			if (!active.has(session)) { session.slot = null; }
		}
		const used = new Set([...active.keys()].map((session) => session.slot).filter((slot) => slot !== null));
		let extra = 0;
		for (const [session] of [...active].sort((a, b) => a[1] - b[1])) {
			if (session.slot !== null) { continue; }
			let slot = 0;
			while (used.has(slot)) { slot++; }
			session.slot = slot < SLOTS ? slot : extra++ % SLOTS;
			used.add(slot);
		}
	}

	return {
		handle(ev, now) {
			if (!ev.session) { return; }
			if (ended.has(ev.session)) {
				if (ev.ts <= ended.get(ev.session)) { return; }
				ended.delete(ev.session);
			}
			if (ev.event === "SessionEnd") {
				sessions.delete(ev.session);
				ended.set(ev.session, ev.ts);
				return;
			}
			const session = sessionFor(ev.session);
			session.lastSeen = now;
			if (ev.cwd) { session.cwd = ev.cwd; }
			// Um fim de turno atrasado, anterior a mensagem atual, nao vale mais nada.
			if (OUTCOME_EVENTS.has(ev.event) && ev.ts < session.promptAt) { return; }
			applyEnding(session, ev);
			applyRule(session, ev, now);
		},

		// Tudo o que esta tocando agora, do mais importante ao menos.
		view(now) {
			forgetSilent(now);
			const items = [];
			const active = new Map();   // sessao -> inicio do efeito mais antigo
			for (const session of sessions.values()) {
				for (const entry of playing(session, now)) {
					items.push({ owner: session, effect: entry.effect, since: entry.since });
					active.set(session, Math.min(entry.since, active.get(session) ?? Infinity));
				}
			}
			assignSlots(active);
			return {
				items: ranked(items).map(({ owner, effect, since }) => ({ session: owner.id, effect, since, slot: owner.slot, project: owner.cwd })),
			};
		},

		sessions(now) {
			forgetSilent(now);
			return [...sessions.values()].map((s) => ({
				session: s.id, project: s.cwd, slot: s.slot, effect: ranked(playing(s, now))[0]?.effect ?? null, lastSeen: s.lastSeen,
			}));
		},
	};
}
