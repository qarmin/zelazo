#!/usr/bin/env node
// Usage: node tools/web_bridge.mjs [dir=tmp/web] [port=8000]
// Serves the page built by `just web-build` and bridges the control protocol: open http://localhost:<port>/?control in any
// browser (also on a phone in the same network) and write JSON-RPC requests, one per line, on stdin; the answers go to
// stdout, one line each. Logs go to stderr.
import http from "node:http";
import fs from "node:fs";
import path from "node:path";
import readline from "node:readline";

const dir = path.resolve(process.argv[2] ?? "tmp/web");
const port = Number(process.argv[3] ?? 8000);
const POLL_TIMEOUT_MS = 25000;
const TYPES = { ".html": "text/html", ".js": "text/javascript", ".wasm": "application/wasm" };

const requests = [];
let waiting = null;
let answerSink = null;

function deliver() {
  if (waiting && requests.length > 0) {
    const { response, timer } = waiting;
    clearTimeout(timer);
    waiting = null;
    response.writeHead(200, { "content-type": "text/plain" }).end(requests.shift().line);
  }
}

const server = http.createServer((request, response) => {
  const url = new URL(request.url, "http://localhost");
  if (url.pathname === "/__zelazo/next") {
    if (waiting) clearTimeout(waiting.timer);
    waiting?.response.writeHead(204).end();
    const timer = setTimeout(() => {
      waiting = null;
      response.writeHead(204).end();
    }, POLL_TIMEOUT_MS);
    waiting = { response, timer };
    deliver();
  } else if (url.pathname === "/__zelazo/answer" && request.method === "POST") {
    let body = "";
    request.on("data", (chunk) => (body += chunk));
    request.on("end", () => {
      response.writeHead(204).end();
      answerSink?.(body);
    });
  } else {
    const file = path.join(dir, url.pathname === "/" ? "index.html" : path.normalize(url.pathname));
    if (!file.startsWith(dir) || !fs.existsSync(file) || fs.statSync(file).isDirectory()) {
      response.writeHead(404).end();
      return;
    }
    response.writeHead(200, { "content-type": TYPES[path.extname(file)] ?? "application/octet-stream" });
    fs.createReadStream(file).pipe(response);
  }
});
server.listen(port, "0.0.0.0", () => console.error(`bridge: serving ${dir} on http://localhost:${port}/?control , requests on stdin`));

const queue = readline.createInterface({ input: process.stdin });
let chain = Promise.resolve();
queue.on("line", (line) => {
  if (line.trim() === "") return;
  chain = chain.then(
    () =>
      new Promise((resolve) => {
        answerSink = (answer) => {
          answerSink = null;
          console.log(answer);
          resolve();
        };
        requests.push({ line });
        deliver();
      }),
  );
});
queue.on("close", () => chain.then(() => server.close(() => process.exit(0))));
