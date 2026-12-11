import * as Moq from "@moq/lite";
import * as Watch from "@moq/watch";

const p = new URLSearchParams(location.search);
const speaker = p.get("speaker");
const url = new URL("https://moq.nostrnests.com:4443");
url.pathname = "/" + p.get("ns");
url.searchParams.set("jwt", p.get("token"));

// As NestsUI-v2 src/transport/moq-transport.ts connects and listens.
const conn = new Moq.Connection.Reload({
  url, enabled: true, delay: { initial: 1000, multiplier: 2, max: 30000 }, webtransport: {}, websocket: {},
});
conn.status.watch((s) => console.log("RESULT status " + s));
let listening = false, analyser = null, buf = null;
function onAnnounced(announced) {
  for (const path of announced) {
    console.log("RESULT announced " + path);
    if (path === speaker && !listening) { listening = true; listen(path); }
  }
}
conn.announced.subscribe(onAnnounced);
setInterval(() => onAnnounced(conn.announced.peek()), 1000);

function listen(pubkey) {
  const broadcast = new Watch.Broadcast({ connection: conn.established, enabled: true, name: Moq.Path.from(pubkey), reload: true, announced: conn.announced });
  const sync = new Watch.Sync({ latency: 150 });
  const source = new Watch.Audio.Source(sync, { broadcast });
  const decoder = new Watch.Audio.Decoder(source, { enabled: true });
  setInterval(() => {
    const root = decoder.root.peek(), ctx = decoder.context.peek();
    if (root && ctx && !analyser) {
      analyser = ctx.createAnalyser(); analyser.fftSize = 2048; buf = new Float32Array(analyser.fftSize);
      const sink = ctx.createGain(); sink.gain.value = 0;
      root.connect(analyser); analyser.connect(sink); sink.connect(ctx.destination); ctx.resume();
    }
    let rms = 0;
    if (analyser) { analyser.getFloatTimeDomainData(buf); rms = Math.sqrt(buf.reduce((a, v) => a + v * v, 0) / buf.length); }
    const j = (v) => { try { return JSON.stringify(v) } catch { return String(v) } };
    console.log("RESULT stage active=" + !!broadcast.active.peek() + " catalog=" + j(broadcast.catalog.peek()) + " available=" + j(source.available.peek()) + " track=" + source.track.peek() + " config=" + j(source.config.peek()));
    console.log("RESULT dec bytes=" + (decoder.stats.peek()?.bytesReceived ?? 0) + " stalled=" + decoder.stalled.peek() + " ts=" + decoder.timestamp.peek() + " t=" + (ctx ? ctx.currentTime.toFixed(2) : "-"));
    console.log("RESULT level " + rms.toFixed(3) + " stats " + JSON.stringify(decoder.stats.peek() ?? null) + " ctx " + (ctx ? ctx.state + "@" + ctx.sampleRate : "none"));
  }, 1000);
}
