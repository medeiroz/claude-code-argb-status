# Nova interface: efeitos e regras (aprovado em 27/11/2026)

## Por quê

- A página antiga era feia e não deixava escolher ferramentas.
- Sinais com nome fixo (`done`, `working`) confundiam: a pessoa quer criar efeitos e ligá-los aos hooks.
- Cor fixa por até 1 h atrapalhava. Tudo pulsa e devolve o efeito original.

## Abordagens consideradas

1. **Biblioteca de efeitos + lista de regras (escolhida).** Regras com filtro de ferramenta e de tipo.
2. Uma tabela por hook com um seletor ao lado: não comporta várias regras para o mesmo hook (uma por ferramenta).
3. Manter os sinais e só repintar a página: não resolve o filtro nem os efeitos próprios.

## Modelo

- `effects` (lista; a ordem é a prioridade): `id`, `name`, `color`, `color2`, `style` (`pulse` | `blink`),
  `times`, `periodMs`, `zone`.
- `rules` (lista): `id`, `event`, `tools` (nomes; `*` no fim vale como prefixo), `kinds`, `effect`,
  `repeatSec` (0 = toca uma vez; maior que 0 = repete enquanto a situação durar, até esse limite).
- Entre as regras que servem a um evento, vence a mais específica (ferramenta exata > prefixo > tipo > geral);
  empate: a primeira.
- Efeito de espera (pergunta, permissão, formulário) e efeito que repete são interrompidos quando a situação
  acaba. Os demais tocam até o fim.
- Listas no `config.json` substituem as do padrão por inteiro (é o que permite excluir um item).
- Sem migração: não existe `config.json` no formato antigo. Se aparecer `signals` ou `events`, o serviço avisa.

## Padrões

Atenção (laranja, 8×), Erro, Limite de uso, Pronto mas segue (verde/azul), Pronto (verde), Etapa (azul),
Resumindo (roxo escuro, repete até 3 min).

## Fora do escopo

Brilho por efeito e cor por projeto (o projeto só pode ser silenciado).
