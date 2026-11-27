import test from "node:test";
import assert from "node:assert/strict";
import { summarize } from "../plugin/service/summarize.mjs";

const base = { session_id: "s1", cwd: "C:/proj", hook_event_name: "Stop" };

test("keeps only what the lights need and drops conversation content", () => {
  const event = summarize({
    ...base, hook_event_name: "UserPromptSubmit", prompt: "segredo", transcript_path: "x", session_title: "t",
  }, 1000);
  assert.deepEqual(event, { event: "UserPromptSubmit", session: "s1", agent: "", tool: "", sub: "", call: "", cwd: "C:/proj", ts: 1000 });
});

test("never carries tool input or output", () => {
  const event = summarize({
    ...base, hook_event_name: "PostToolUse", tool_name: "Bash", tool_input: { command: "segredo" }, tool_response: "segredo",
  }, 1);
  assert.equal(JSON.stringify(event).includes("segredo"), false);
  assert.equal(event.tool, "Bash");
});

test("uses the notification type as sub-kind", () => {
  const event = summarize({ ...base, hook_event_name: "Notification", notification_type: "idle_prompt", message: "m" }, 1);
  assert.equal(event.sub, "idle_prompt");
});

test("uses the API error as sub-kind of StopFailure", () => {
  assert.equal(summarize({ ...base, hook_event_name: "StopFailure", error: "rate_limit" }, 1).sub, "rate_limit");
});

test("marks a Stop that leaves background work running", () => {
  assert.equal(summarize({ ...base, background_tasks: [{ id: "a", status: "running" }] }, 1).sub, "background");
});

test("does not count finished background tasks", () => {
  assert.equal(summarize({ ...base, background_tasks: [{ id: "a", status: "completed" }] }, 1).sub, "");
});

test("recognises a finished step in the desktop task list", () => {
  const advance = summarize({ ...base, hook_event_name: "PostToolUse", tool_name: "mcp__ccd_turn__update_plan", tool_input: { advance: true } }, 1);
  const done = summarize({ ...base, hook_event_name: "PostToolUse", tool_name: "mcp__ccd_turn__update_plan", tool_input: { done: [2] } }, 1);
  const fresh = summarize({ ...base, hook_event_name: "PostToolUse", tool_name: "mcp__ccd_turn__update_plan", tool_input: { items: [] } }, 1);
  assert.equal(advance.sub, "step");
  assert.equal(done.sub, "step");
  assert.equal(fresh.sub, "");
});

test("identifies the subagent and the elicitation server", () => {
  assert.equal(summarize({ ...base, agent_id: "ag1" }, 1).agent, "ag1");
  assert.equal(summarize({ ...base, hook_event_name: "Elicitation", mcp_server_name: "notion" }, 1).tool, "notion");
});
