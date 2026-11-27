// Regra do projeto cujo caminho e o prefixo mais longo da pasta da sessao.
const normalize = (path) => String(path ?? "").replace(/\\/g, "/").replace(/\/+$/, "").toLowerCase();

export function projectRule(config, cwd) {
	const folder = normalize(cwd);
	const match = Object.keys(config.projects ?? {})
		.filter((path) => folder === normalize(path) || folder.startsWith(`${normalize(path)}/`))
		.sort((a, b) => b.length - a.length)[0];
	return match === undefined ? null : config.projects[match];
}
