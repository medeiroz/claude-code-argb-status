# claude-code-argb-status

As luzes do gabinete mostram o que as sessões do Claude Code estão fazendo e voltam ao seu efeito.
O plugin do Claude Code se chama `argb-status`.

## Antes de instalar

> **Feito para uma montagem específica.** O plugin do SignalRGB só controla a placa-mãe COLORFUL CVN B850M GAMING
> FROZEN V14A (USB `2F4C:1013`), com todos os LEDs ligados nas posições 120 a 139 da controladora. Em outro
> hardware é preciso adaptar `signalrgb/ARGB_Status_Colorful.js` e as zonas em `plugin/service/config.mjs`.

Precisa de Windows, [SignalRGB](https://signalrgb.com/), [Node.js](https://nodejs.org/) e
[Claude Code](https://code.claude.com/docs).

## Como se configura

Você cria **efeitos** e escreve **regras** que dizem qual efeito cada momento acende.

- Página: http://127.0.0.1:17918/
- Comando no Claude Code: `/argb-status:config`
- Arquivo: `%USERPROFILE%\.argb-status\config.json`

Um efeito tem cor (uma ou duas), movimento (pulsar ou piscar), velocidade, quantas vezes e onde acende. A ordem da
lista é a prioridade. Uma regra escolhe o momento (hook), as ferramentas ou o tipo, o efeito e, nos momentos que têm
fim, se ele repete enquanto durar.

## Regras padrão

| Quando | Efeito | Dura |
|---|---|---|
| Pergunta, plano para aprovar, permissão, formulário de conector | Atenção: laranja | 8 pulsos (12 s); sai antes se você responder |
| Terminou | Pronto: verde | 3 pulsos (2,1 s) |
| Terminou com tarefa em segundo plano | Pronto, mas segue: verde e azul | 4 pulsos (2,8 s) |
| Subagente, tarefa ou etapa concluída | Etapa: azul | 3 pulsos (2,1 s) |
| Erro da API | Erro: vermelho | 5 pulsos (3,5 s) |
| Limite de uso | Limite de uso: roxo | 5 pulsos (7,5 s) |
| Resumindo a conversa | Resumindo: roxo escuro | repete até terminar, máx. 3 min |

Várias sessões: por padrão aparece o efeito mais alto na lista. Há também revezamento e fatias do anel.

## Como funciona

```
Claude Code ── hooks ──► serviço local (127.0.0.1:17918) ── UDP 17917 ──► plugin no SignalRGB ──► LEDs
```

- `plugin/`: plugin do Claude Code (hooks, serviço em Node, página e comando de configuração).
- `signalrgb/`: plugin próprio da controladora. Pinta a camada por cima do efeito; sem mensagens por meio segundo, o efeito reaparece sozinho.
- `tools/enviar-camada.mjs`: manda uma cor ao plugin, para teste.

Os hooks apenas observam: nunca aprovam nem negam nada.

- **Abertura da sessão e cada mensagem sua** rodam um processo curto, que liga o serviço se ele estiver parado.
  A abertura espera por ele.
- **Todos os outros eventos** o Claude Code entrega direto ao serviço por HTTP, sem abrir processo. Ele espera a
  resposta, que leva milissegundos (limite de 2 s).
- O relógio das luzes só roda enquanto há um efeito tocando.

### Privacidade

Na entrega por HTTP, o serviço **recebe o evento inteiro**, com mensagens, comandos e resultados de ferramentas.
Tudo acontece neste computador (`127.0.0.1`). Ele aproveita nome do evento, sessão, pasta, nome da ferramenta e uma
impressão digital da chamada, e descarta o resto sem gravar. Em `seen.json` ficam só as pastas e ferramentas vistas,
para a página oferecer como opção.

## Instalar e remover

```powershell
git clone https://github.com/medeiroz/claude-code-argb-status.git
```

```powershell
cd claude-code-argb-status
```

```powershell
pwsh -File install.ps1
```

```powershell
pwsh -File uninstall.ps1
```

A instalação copia tudo para `%USERPROFILE%\.argb-status\app` e guarda o plugin anterior em
`%USERPROFILE%\.argb-status\backup`.

No SignalRGB, o dispositivo tem três ajustes: ligar/desligar os avisos, limite de energia (padrão 35% do branco
total, para o conector não amarelar o branco) e cor ao desligar.

## Testes

```powershell
npm test
```

## Limites

- Só funciona com o SignalRGB aberto.
- Se o serviço cair no meio de uma resposta, o Claude Code segue normalmente, mas mostra avisos de erro de hook até
  a sua próxima mensagem, que o religa.
- A porta 17918 está escrita em `plugin/hooks/hooks.json`. Se outro programa a ocupar, é ele que recebe os eventos.
- Interromper o Claude no meio não gera evento de término.
- Se você recusar um pedido ou fechar uma pergunta com Esc, o laranja termina os pulsos e para.
- Efeito que repete (permissão, por exemplo) pode durar até o comando aprovado terminar.
- Sessões na nuvem ou em outra máquina não alcançam este PC.
- Feito para esta montagem: todos os LEDs respondem nas posições 120 a 139 da controladora. Se os cabos forem
  divididos entre conectores, o mapa do plugin precisa ser refeito.
- `WorktreeCreate`, `WorktreeRemove`, `PreSkillShellCommand`, `PreModelSwitch`, `MessageDisplay`, `FileChanged`
  e `Setup` ficam de fora: podem bloquear ou substituir funções, são muito frequentes ou não se aplicam.

## Créditos e licença

O protocolo da controladora foi aprendido com o plugin da comunidade do SignalRGB para placas-mãe chinesas
(nollie/chinese-motherboard); o plugin deste repositório foi escrito do zero. Projeto independente, sem vínculo com
Anthropic, SignalRGB ou Colorful.

[MIT](LICENSE)
