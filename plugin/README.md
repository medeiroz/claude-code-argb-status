# argb-status

Mostra nas luzes do gabinete o que as sessões do Claude Code estão fazendo: por padrão, pulsos laranja quando precisa
de você, verdes quando termina e azuis em etapas e subagentes. Efeitos e regras são seus para mudar. O efeito escolhido
no SignalRGB volta sozinho.

Precisa do SignalRGB aberto com o plugin `ARGB_Status_Colorful.js`. Os hooks apenas observam: nunca aprovam,
negam ou atrasam o Claude Code. O serviço escuta somente em 127.0.0.1 e não recebe prompts nem comandos.

Configuração: http://127.0.0.1:17918/ ou o comando `/argb-status:config`.
