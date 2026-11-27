// Escolhe a regra que responde a um evento. Vence a mais especifica; no empate, a primeira.
function toolScore(patterns, tool) {
	if (patterns.length === 0) { return 0; }
	if (patterns.includes(tool)) { return 4; }
	return patterns.some((p) => p.endsWith("*") && tool.startsWith(p.slice(0, -1))) ? 2 : null;
}

export function findRule(rules, ev) {
	const kind = ev.sub || "normal";
	let best = null;
	let bestScore = -1;
	for (const rule of rules) {
		if (rule.event !== ev.event || (rule.kinds.length > 0 && !rule.kinds.includes(kind))) { continue; }
		const tool = toolScore(rule.tools, ev.tool);
		if (tool === null) { continue; }
		const score = tool + (rule.kinds.length > 0 ? 1 : 0);
		if (score > bestScore) { [best, bestScore] = [rule, score]; }
	}
	return best;
}
