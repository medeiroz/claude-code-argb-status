// Reduz a entrada de um hook ao minimo que as luzes precisam.
// Prompts, comandos e respostas ficam de fora: nada alem deste resumo e guardado.
import { createHash } from "node:crypto";

const STEP_TOOLS = new Set(["mcp__ccd_turn__update_plan"]);
const FINISHED = new Set(["completed", "failed", "killed", "cancelled", "done"]);
// A resposta muda a entrada destas ferramentas, entao elas sao casadas so pelo nome.
const BY_NAME = new Set(["AskUserQuestion", "ExitPlanMode"]);

// Impressao digital da chamada: distingue duas chamadas paralelas sem levar o conteudo.
function callId(input) {
	if (input.tool_input === undefined || BY_NAME.has(input.tool_name)) { return ""; }
	return createHash("sha256").update(JSON.stringify(input.tool_input)).digest("hex").slice(0, 12);
}

function subKind(input) {
	switch (input.hook_event_name) {
		case "SubagentStop":
			// Agentes internos do aplicativo (sugestoes, /btw) chegam com o tipo vazio.
			return input.agent_type === "" ? "internal" : "";
		case "Notification":
			return input.notification_type ?? "";
		case "StopFailure":
			return typeof input.error === "string" ? input.error : "";
		case "Stop": {
			const tasks = Array.isArray(input.background_tasks) ? input.background_tasks : [];
			return tasks.some((task) => !FINISHED.has(task?.status)) ? "background" : "";
		}
		case "PostToolUse": {
			const args = input.tool_input ?? {};
			const finished = args.advance === true || (Array.isArray(args.done) && args.done.length > 0);
			return STEP_TOOLS.has(input.tool_name) && finished ? "step" : "";
		}
		default:
			return "";
	}
}

export function summarize(input, ts) {
	return {
		event: String(input.hook_event_name ?? ""),
		session: String(input.session_id ?? ""),
		agent: String(input.agent_id ?? ""),
		tool: String(input.tool_name ?? input.mcp_server_name ?? ""),
		sub: String(subKind(input)),
		call: callId(input),
		cwd: String(input.new_cwd ?? input.cwd ?? ""),
		ts,
	};
}
