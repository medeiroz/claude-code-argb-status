---
name: config
description: Ajusta as luzes do gabinete que avisam sobre o Claude Code (efeitos, cores, pulsos, brilho, qual momento ou ferramenta acende o quê, várias sessões, não perturbe, projetos silenciados). Use quando a pessoa pedir para mudar, testar ou entender esses avisos.
---

# Configurar o argb-status

Um serviço local (só em 127.0.0.1) guarda o que está tocando em cada sessão e envia as cores ao plugin do SignalRGB.

- Arquivo do usuário: `~/.argb-status/config.json` (só precisa conter o que difere do padrão).
- Página visual: http://127.0.0.1:17918/
- Configuração em vigor, padrões, erros e ferramentas já vistas: `GET http://127.0.0.1:17918/config`
- Sessões e o que está aceso: `GET http://127.0.0.1:17918/state`
- Testar um efeito no gabinete: `POST http://127.0.0.1:17918/test` com `{"effect": "attention"}` e `Content-Type: application/json`

Se o serviço não responder, ele volta sozinho na próxima sessão ou mensagem do Claude Code (também a bandeja do programa o inicia junto com o Windows).

## Como alterar

1. Leia `GET /config` para ver os valores em vigor.
2. Edite `~/.argb-status/config.json`, sem apagar o que a pessoa já tem. O serviço recarrega em cerca de 2 segundos.
3. `effects` e `rules` são listas que **substituem** as do padrão: ao mudar uma delas, escreva a lista inteira
   (parta da que `GET /config` devolve).
4. Confira `errors` em `GET /config`. Com erro, a configuração anterior continua valendo.
5. Ofereça testar o efeito alterado.

## Formato

```json
{
  "enabled": true,
  "brightness": 35,
  "quietHours": ["23:00", "08:00"],
  "sessions": { "mode": "priority", "rotateSec": 4, "expireMinutes": 60 },
  "effects": [
    { "id": "step", "name": "Etapa", "color": "#0030ff", "color2": null, "style": "pulse", "times": 3, "periodMs": 700, "zone": "all" }
  ],
  "rules": [
    { "id": "testes", "event": "PostToolUse", "tools": ["Bash", "mcp__notion__*"], "kinds": [], "effect": "step", "repeatSec": 0 }
  ],
  "projects": { "C:/caminho/do/projeto": { "mute": true } }
}
```

- `effects`: a ordem é a prioridade. `style`: `pulse`, `blink` ou `chase`. Em `chase` o gabinete assume a cor
  `background` (padrão `#000000`, tudo apagado) e uma luz de cor `color` corre pelas fans: `periodMs` é o tempo de
  uma volta, `times` o número de voltas, `tail` o rastro em % do anel (10 a 100) e `reverse: true` inverte o sentido.
  O efeito `working` (regra `UserPromptSubmit` com `repeatSec`) é o padrão enquanto o Claude trabalha. `zone`: `all`, `rings`, `frames`, `rear`.
  `color2` alterna com `color` a cada pulso. As cores são os valores enviados aos LEDs (laranja é `#ff1c00`).
- `rules`: `event` é o nome do hook. `tools` filtra pelo nome da ferramenta (`*` no fim vale como prefixo) e só
  existe em `PreToolUse`, `PostToolUse`, `PostToolUseFailure`, `PermissionRequest` e `PermissionDenied`.
  `kinds` filtra o tipo: `notification_type` em `Notification`, erro em `StopFailure`, `normal`/`background` em `Stop`,
  `normal`/`internal` em `SubagentStop`, `step` em `PostToolUse` (etapa da lista do aplicativo). Lista vazia vale para tudo.
- `repeatSec` maior que 0 repete o efeito enquanto a situação durar (até esse limite). Só em `PreToolUse`,
  `PermissionRequest`, `Elicitation`, `Notification`, `UserPromptSubmit`, `SubagentStart` e `PreCompact`.
- Entre regras que servem ao mesmo evento vence a mais específica; no empate, a primeira.
- `sessions.mode`: `priority` (mostra o mais importante), `rotate` (alterna entre sessões), `slices` (um ponto do anel por sessão, até 6).

## Limites

- Interromper o Claude no meio não gera evento de término.
- Sessões na nuvem ou em outra máquina não alcançam este PC.
- As luzes só mudam com o SignalRGB aberto.
