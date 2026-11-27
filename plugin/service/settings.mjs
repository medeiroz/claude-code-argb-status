// Onde ficam os arquivos e as portas. As variaveis de ambiente permitem mudar sem editar codigo.
import { homedir } from "node:os";
import { join } from "node:path";

export function settings(env = process.env) {
	return {
		home: env.ARGB_STATUS_HOME || join(homedir(), ".argb-status"),
		httpPort: Number(env.ARGB_STATUS_HTTP_PORT) || 17918,
		udpPort: Number(env.ARGB_STATUS_UDP_PORT) || 17917,
	};
}
