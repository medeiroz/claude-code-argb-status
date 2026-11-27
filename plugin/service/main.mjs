// Ponto de entrada do servico. Se ja houver uma copia na porta, sai em silencio.
import { settings } from "./settings.mjs";
import { startService } from "./server.mjs";

try {
	await startService({ ...settings(), onShutdown: () => process.exit(0) });
} catch (error) {
	if (error.code !== "EADDRINUSE") {
		console.error(error.message);
		process.exitCode = 1;
	}
}
