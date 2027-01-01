// What the built-app checks share: a DevTools protocol session with the app's
// pages, and the few things done to Windows from outside it.
import { execFileSync } from "node:child_process";

export const PORT = 9333;

export const sleep = (ms) => new Promise((done) => setTimeout(done, ms));

export const powershell = (command) => execFileSync("powershell",
  ["-NoProfile", "-NonInteractive", "-EncodedCommand", Buffer.from(command, "utf16le").toString("base64")],
  { encoding: "utf8", stdio: ["ignore", "pipe", "ignore"] }).trim();

export async function until(what, probe, timeout = 60_000) {
  const end = Date.now() + timeout;
  while (Date.now() < end) {
    const value = await probe().catch(() => null);
    if (value) return value;
    await sleep(250);
  }
  throw new Error(`timed out waiting for ${what}`);
}

export const targets = async () => {
  const response = await fetch(`http://127.0.0.1:${PORT}/json/list`, { signal: AbortSignal.timeout(5_000) });
  return (await response.json()).filter((target) => target.type === "page");
};

/** A DevTools protocol session with one page. */
export async function attach(target) {
  const socket = new WebSocket(target.webSocketDebuggerUrl);
  await new Promise((done, fail) => {
    socket.onopen = done;
    socket.onerror = () => fail(new Error("debugger socket failed"));
  });
  let id = 0;
  const pending = new Map();
  const log = [];
  socket.onmessage = ({ data }) => {
    const message = JSON.parse(data);
    if (message.id) {
      pending.get(message.id)?.(message);
      pending.delete(message.id);
      return;
    }
    let text = "";
    if (message.method === "Log.entryAdded") text = message.params.entry.text;
    if (message.method === "Runtime.consoleAPICalled") {
      text = message.params.args.map((arg) => arg.value ?? arg.description ?? "").join(" ");
    }
    if (/IPC custom protocol failed|Content Security Policy/i.test(text)) log.push(text);
    if (message.method === "Runtime.exceptionThrown") {
      const details = message.params.exceptionDetails;
      log.push(`uncaught: ${details.exception?.description ?? details.text}`);
    }
  };
  const send = (method, params = {}) => new Promise((done, fail) => {
    const mine = ++id;
    pending.set(mine, (reply) => (reply.error ? fail(new Error(reply.error.message)) : done(reply.result)));
    socket.send(JSON.stringify({ id: mine, method, params }));
    setTimeout(() => fail(new Error(`${method} timed out`)), 60_000).unref();
  });
  const run = async (expression) => {
    const { result, exceptionDetails } = await send("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true });
    if (exceptionDetails) throw new Error(exceptionDetails.exception?.description ?? exceptionDetails.text);
    return result.value;
  };
  await send("Runtime.enable");
  await send("Log.enable");
  return { send, run, log };
}

export const click = (page, label) => until(`button ${label}`, () => page.run(`(() => {
  const button = [...document.querySelectorAll("button")].find(
    (b) => b.textContent.trim() === ${JSON.stringify(label)} && b.checkVisibility() && !b.disabled);
  button?.click();
  return Boolean(button);
})()`));
