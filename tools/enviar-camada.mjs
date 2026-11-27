// Ferramenta de teste: manda uma camada fixa ao plugin do SignalRGB.
// Uso: node enviar-camada.mjs <RRGGBBAA> <segundos> [primeiroLed] [quantidade]
import dgram from "node:dgram";

const [color = "FF6000FF", seconds = "5", first = "0", count = "20"] = process.argv.slice(2);
const leds = Array.from({ length: 20 }, (_, i) => (i >= Number(first) && i < Number(first) + Number(count) ? color : "00000000")).join("");
const packet = Buffer.from(`CARG1:500:${leds}`, "ascii");
const socket = dgram.createSocket("udp4");
const end = Date.now() + Number(seconds) * 1000;
let sent = 0;

const timer = setInterval(() => {
	if (Date.now() > end) {
		clearInterval(timer);
		socket.close();
		console.log(`${sent} pacotes enviados`);
		return;
	}
	socket.send(packet, 17917, "127.0.0.1");
	sent++;
}, 50);
