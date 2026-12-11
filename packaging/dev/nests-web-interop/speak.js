import * as Moq from "@moq/lite";
import * as Publish from "@moq/publish";

// As NestsUI-v2 src/transport/moq-transport.ts publishes the microphone.
const p = new URLSearchParams(location.search);
const url = new URL("https://moq.nostrnests.com:4443");
url.pathname = "/" + p.get("ns");
url.searchParams.set("jwt", p.get("token"));
const conn = new Moq.Connection.Reload({
  url, enabled: true, delay: { initial: 1000, multiplier: 2, max: 30000 }, webtransport: {}, websocket: {},
});
conn.status.watch((s) => console.log("RESULT status " + s));
const microphone = new Publish.Source.Microphone({ enabled: true });
microphone.source.subscribe((s) => console.log("RESULT mic " + (s ? "acquired" : "none")));
new Publish.Broadcast({
  connection: conn.established, enabled: true, name: Moq.Path.from(p.get("speaker")),
  audio: { source: microphone.source, enabled: true },
});
