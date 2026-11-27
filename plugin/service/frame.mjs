// Transforma a visao do motor nas 20 cores (RRGGBBAA) da camada. Sem E/S.
const LEDS = 20;
const CLEAR = "00000000";
const SLICE_LEDS = 6;
const PULSE_FLOOR = 0.25;

function quiet(config, now) {
	if (!config.quietHours) { return false; }
	const minutes = (text) => Number(text.slice(0, 2)) * 60 + Number(text.slice(3));
	const [from, to] = config.quietHours.map(minutes);
	const date = new Date(now);
	const at = date.getHours() * 60 + date.getMinutes();
	return from <= to ? at >= from && at < to : at >= from || at < to;
}

// Cor de um efeito neste instante, como "rrggbbaa" opaco (preto na fase apagada do piscar).
function colorAt(config, effect, since, now) {
	const elapsed = Math.max(0, now - since);
	const phase = (elapsed % effect.periodMs) / effect.periodMs;
	const color = effect.color2 && Math.floor(elapsed / effect.periodMs) % 2 === 1 ? effect.color2 : effect.color;
	const level = effect.style === "blink"
		? Number(phase < 0.5)
		: PULSE_FLOOR + (1 - PULSE_FLOOR) * (1 - Math.cos(2 * Math.PI * phase)) / 2;
	const scale = level * (config.brightness / 100);
	const channels = [1, 3, 5].map((i) => Math.round(parseInt(color.slice(i, i + 2), 16) * scale));
	return `${channels.map((c) => c.toString(16).padStart(2, "0")).join("")}ff`;
}

// O item mais importante de cada sessao (os itens chegam em ordem de importancia).
function topPerSession(items) {
	const seen = new Set();
	return items.filter((item) => !seen.has(item.session) && seen.add(item.session));
}

export function render(view, now, config) {
	if (!config.enabled || quiet(config, now) || view.items.length === 0) { return null; }
	const leds = Array(LEDS).fill(CLEAR);
	const effects = new Map(config.effects.map((effect) => [effect.id, effect]));
	const paint = (item, indexes) => {
		const effect = effects.get(item.effect);
		const color = colorAt(config, effect, item.since, now);
		for (const i of indexes ?? config.zones[effect.zone] ?? config.zones.all) { leds[i] = color; }
	};
	const items = view.items.filter((item) => effects.has(item.effect));
	if (items.length === 0) { return null; }
	const { mode, rotateSec } = config.sessions;

	if (mode === "slices") {
		// Anel i e o LED de moldura correspondente; o fan traseiro mostra o mais importante.
		// Pintado do menos ao mais importante: com mais de 6 sessoes, o importante fica por cima.
		const tops = topPerSession(items);
		for (const item of [...tops].reverse()) { paint(item, [item.slot, item.slot + SLICE_LEDS]); }
		paint(tops[0], config.zones.rear ?? []);
	} else if (mode === "rotate") {
		const tops = topPerSession(items);
		// O que acabou de chegar aparece primeiro; depois as sessoes se revezam.
		const arrived = tops.filter((item) => now - item.since < rotateSec * 1000).sort((a, b) => b.since - a.since)[0];
		paint(arrived ?? tops[Math.floor(now / (rotateSec * 1000)) % tops.length]);
	} else {
		// O mais importante e pintado por ultimo; os demais aparecem nas zonas que ele nao cobre.
		for (const item of [...items].reverse()) { paint(item); }
	}
	return leds;
}

export function encode(leds, ttlMs) {
	return `CARG1:${ttlMs}:${leds.join("")}`;
}
