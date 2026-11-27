// ARGB Status - plugin do SignalRGB para a COLORFUL CVN B850M GAMING FROZEN V14A (USB 2F4C:1013).
// O efeito escolhido no SignalRGB continua rodando; este plugin pinta por cima dele a camada
// recebida por UDP (127.0.0.1) do servico argb-status. Sem mensagens, a camada expira sozinha.
//
// Protocolo da controladora (aprendido com o plugin da comunidade nollie/chinese-motherboard e
// confirmado em teste): relatorio de 65 bytes, 00 01 00 88 <pacote> + 20 trios RGB; pacote FF aplica.
import udp from "@SignalRGB/udp";

export function Name() { return "ARGB Status Colorful"; }
export function VendorId() { return 0x2f4c; }
export function ProductId() { return 0x1013; }
export function Publisher() { return "argb-status"; }
export function Documentation() { return "troubleshooting/plugins"; }
export function Size() { return [1, 1]; }
export function DeviceType() { return "lightingcontroller"; }
export function Validate(endpoint) {
	return endpoint.interface === 1 && endpoint.usage === 0x0001 && endpoint.usage_page === 0xff01;
}
export function ConflictingProcesses() { return ["iGameCenter.Service.exe"]; }
export function ImageUrl() { return ""; }
/* global
shutdownColor:readonly
brightnessLimit:readonly
overlayEnabled:readonly
*/
export function ControllableParameters() {
	return [
		{ "property": "overlayEnabled", "group": "lighting", "label": "Avisos do Claude Code", "type": "boolean", "default": "true" },
		{ "property": "brightnessLimit", "group": "lighting", "label": "Limite de energia (% de branco total)", "min": "10", "max": "100", "step": "1", "type": "number", "default": "35" },
		{ "property": "shutdownColor", "group": "lighting", "label": "Cor ao desligar", "min": "0", "max": "360", "type": "color", "default": "#404040" },
	];
}

const PORT = 17917;
const FRAME_LEDS = 220;       // tamanho do quadro que a controladora espera
const PACKET_LEDS = 20;
const OFFSET = 120;           // unico trecho com algo ligado nesta montagem
const LED_COUNT = 20;
const SUBDEVICE = "Gabinete ARGB";   // mesmo nome de antes: o layout salvo continua valendo
const MAX_TTL_MS = 2000;

// Posicoes no layout (mapa feito LED a LED pela webcam).
const POSITIONS = [
	[8, 3], [8, 7], [5, 8], [2, 7], [2, 3], [5, 2],
	[1, 0], [0, 2], [0, 4], [0, 6], [0, 8], [1, 10],
	[3, 0], [5, 0], [7, 0], [9, 0],
	[10, 2], [10, 4], [10, 6], [10, 8]
];
const LED_NAMES = POSITIONS.map((_, i) => `LED ${i + 1}`);
const MESSAGE = /^CARG1:(\d{1,5}):([0-9a-fA-F]{160})$/;

let socket = null;
let overlay = null;           // { until, leds: [[r,g,b,a], ...] }

export function Initialize() {
	device.setName("Colorful CVN B850M");
	device.createSubdevice(SUBDEVICE);
	device.setSubdeviceName(SUBDEVICE, SUBDEVICE);
	device.setSubdeviceSize(SUBDEVICE, 11, 11);
	device.setSubdeviceLeds(SUBDEVICE, LED_NAMES, POSITIONS);
	device.setSubdeviceImageUrl(SUBDEVICE, "");
	device.setFrameRateTarget(60);
	openSocket();
}

export function Render() {
	const colors = POSITIONS.map(([x, y]) => device.subdeviceColor(SUBDEVICE, x, y));
	send(applyOverlay(colors));
}

export function Shutdown() {
	closeSocket();
	const hex = String(shutdownColor).replace("#", "");
	const color = [0, 2, 4].map(i => parseInt(hex.substr(i, 2), 16) || 0);
	send(POSITIONS.map(() => color));
}

function openSocket() {
	try {
		socket = udp.createSocket();
		socket.on("message", onMessage);
		socket.on("error", (code, message) => device.log(`argb-status: erro UDP ${code} ${message}`));
		socket.on("listening", () => device.log(`argb-status: ouvindo UDP na porta ${PORT}`));
		socket.bind(PORT);
	} catch (error) {
		device.log(`argb-status: nao abriu o UDP: ${error}`);
	}
}

function closeSocket() {
	if (!socket) { return; }
	try { socket.close(); } catch (error) { device.log(`argb-status: ao fechar UDP: ${error}`); }
	socket = null;
}

function onMessage(message) {
	// O SignalRGB escuta em todas as redes (ignora o endereco no bind): aceita so este computador.
	if (!message || message.address !== "127.0.0.1") { return; }
	const match = MESSAGE.exec(String(message.data).trim());
	if (!match) { return; }
	const ttl = Math.min(parseInt(match[1], 10), MAX_TTL_MS);
	const hex = match[2];
	const leds = [];
	for (let i = 0; i < LED_COUNT; i++) {
		leds.push([0, 2, 4, 6].map(k => parseInt(hex.substr(i * 8 + k, 2), 16)));
	}
	overlay = { until: Date.now() + ttl, leds: leds };
}

function applyOverlay(colors) {
	if (!overlay || String(overlayEnabled) === "false") { return colors; }
	if (Date.now() > overlay.until) { overlay = null; return colors; }
	return colors.map((base, i) => {
		const [r, g, b, a] = overlay.leds[i];
		const mix = a / 255;
		return [r, g, b].map((v, c) => Math.round(base[c] * (1 - mix) + v * mix));
	});
}

// Reduz o quadro inteiro quando ele pediria mais energia do que o conector entrega bem.
function limit(colors) {
	const allowed = (Number(brightnessLimit) / 100) * LED_COUNT * 765;
	const total = colors.reduce((sum, c) => sum + c[0] + c[1] + c[2], 0);
	if (total <= allowed) { return colors; }
	const scale = allowed / total;
	return colors.map(c => c.map(v => Math.floor(v * scale)));
}

function send(colors) {
	const frame = new Array(FRAME_LEDS * 3).fill(0);
	limit(colors).forEach((color, i) => {
		for (let c = 0; c < 3; c++) { frame[(OFFSET + i) * 3 + c] = color[c]; }
	});
	for (let p = 0; p < FRAME_LEDS / PACKET_LEDS; p++) {
		device.write([0x00, 0x01, 0x00, 0x88, p].concat(frame.slice(p * PACKET_LEDS * 3, (p + 1) * PACKET_LEDS * 3)), 65);
	}
	const commit = new Array(65).fill(0);
	commit[1] = 0x01; commit[3] = 0x88; commit[4] = 0xff;
	device.write(commit, 65);
}
