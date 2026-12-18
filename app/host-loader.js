// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//
// The loader's side of embedding ibisOffice in a host's page (`?host=1`): it accepts the host's functions, and offers the host the
// editor's operations (`IbisOfficeHandle`). The editor itself (wasm) is reached through `LoaderHooks`, which main.ts fills in once it
// runs; this file does not import the wasm, so it is tested on its own (www/test/).
//
// Two forms (see ibisoffice-host.ts and publish/docs/web-embedding.md):
//   - same origin (no `origin=`): `window.IbisOffice.connect` receives the host's functions as they are and calls them directly;
//   - another origin (`origin=<host origin>`): hello, then one MessageChannel port that carries requests and answers.
// Nothing here knows of any one host or of any URL: the only things used are the functions the host handed over.
import { HOST_METHODS, IBISOFFICE_HOST_PROTOCOL, } from './ibisoffice-host.js';
/** The part of `window` the loader uses (a fake in the tests). */
/**
 * The options as the editor reads them: `resources.listUrl` (the list of the files fetched on demand) and `resources.fontListUrl` (the list of the fonts) made absolute against `base`
 * (the loader's page), so that a relative address of the host's own server works. Each is decided on its own: one that cannot be made absolute is left out (the editor then uses the
 * public repository's list for it). Nothing else changes.
 */
export function resolveOptionUrls(options, base) {
    const resources = options.resources;
    if (resources === undefined) {
        return options;
    }
    const resolve = (value) => {
        if (typeof value !== 'string' || value.trim() === '') {
            return undefined;
        }
        try {
            return new URL(value.trim(), base).href;
        }
        catch {
            return undefined;
        }
    };
    const { resources: _dropped, ...rest } = options;
    void _dropped;
    const { listUrl: _list, fontListUrl: _font, ...others } = resources;
    void _list;
    void _font;
    const listUrl = resolve(resources.listUrl);
    const fontListUrl = resolve(resources.fontListUrl);
    const kept = { ...others, ...(listUrl === undefined ? {} : { listUrl }), ...(fontListUrl === undefined ? {} : { fontListUrl }) };
    return Object.keys(kept).length === 0 ? rest : { ...rest, resources: kept };
}
/** Waits until `ready()` is true (the editor window exists, so the editor's operations act); rejects with `message` after `timeoutMs`. */
export async function waitForEditor(ready, message, timeoutMs = 60000) {
    const deadline = Date.now() + timeoutMs;
    while (!ready()) {
        if (Date.now() > deadline) {
            throw new Error(message);
        }
        await new Promise((resolve) => setTimeout(resolve, 25));
    }
}
const toString = Object.prototype.toString;
/** An ArrayBuffer of this or another JavaScript world (`instanceof` is false across worlds). */
export function isArrayBuffer(value) {
    return toString.call(value) === '[object ArrayBuffer]';
}
function describeError(error) {
    if (error && typeof error.message === 'string') {
        return error.message;
    }
    return String(error);
}
function failure(reason, message) {
    return { ok: false, reason, message };
}
/**
 * Whether `url` may be opened by `openUrl`: its scheme (read with `new URL`, not by comparing the start of the string) is https, http
 * or mailto, with no blank or control character in it. The host checks again; the host's check is the one that counts.
 */
export function isAllowedUrl(url) {
    if (typeof url !== 'string' || url.length === 0 || url.length > 8192) {
        return false;
    }
    // eslint-disable-next-line no-control-regex
    if (/[\u0000- \u007f-\u009f]/.test(url)) {
        return false;
    }
    try {
        const protocol = new URL(url).protocol;
        return protocol === 'https:' || protocol === 'http:' || protocol === 'mailto:';
    }
    catch {
        return false;
    }
}
/** How long a call may take, in milliseconds (the design's 60 s, saves 600 s plus 2 s per MB, openFile 120 s). */
export function callTimeoutMs(method, byteLength) {
    switch (method) {
        case 'saveFile':
        case 'saveFileAs':
            return 600000 + Math.ceil(byteLength / (1024 * 1024)) * 2000;
        case 'openFile':
            return 120000;
        case 'readFile':
            // K0212: a file read for the AIアシスタント's folder tools (at most 4 MiB).
            return 30000;
        case 'beforeLocalSave':
            // K0130: the question before a file is downloaded: the design's 60 s, as the others (a host that does not answer in this time has refused).
            return 60000;
        default:
            return 60000;
    }
}
/** One call at a time of each method (a double press of save waits for the first), with a timeout. */
class Session {
    options;
    capabilities;
    invoke;
    emit;
    scale;
    invokeStream;
    chains = new Map();
    closed = false;
    constructor(options, capabilities, invoke, emit, scale, invokeStream = () => Promise.reject(new Error('no streams'))) {
        this.options = options;
        this.capabilities = capabilities;
        this.invoke = invoke;
        this.emit = emit;
        this.scale = scale;
        this.invokeStream = invokeStream;
    }
    stream(method, params, onEvent) {
        const controller = new AbortController();
        let ended = false;
        const deliver = (event) => {
            if (ended || controller.signal.aborted || !event || typeof event !== 'object') {
                return;
            }
            if (event.type === 'done' || event.type === 'error') {
                ended = true;
            }
            onEvent(event);
        };
        const refuse = (message) => {
            void Promise.resolve().then(() => deliver({ type: 'error', code: 'unavailable', message }));
        };
        if (this.closed) {
            refuse('ibisOffice: the host is disconnected');
        }
        else if (!this.capabilities.includes(method)) {
            refuse(`ibisOffice: the host has no ${method}`);
        }
        else {
            this.invokeStream(method, params, deliver, controller.signal).then(() => deliver({ type: 'error', code: 'unavailable', message: `ibisOffice: ${method} ended without an answer` }), (error) => deliver({ type: 'error', code: 'unavailable', message: describeError(error) }));
        }
        return () => {
            ended = true;
            controller.abort();
        };
    }
    call(method, params, bytes) {
        const previous = this.chains.get(method) ?? Promise.resolve();
        const run = previous.then(() => this.callNow(method, params, bytes));
        this.chains.set(method, run.catch(() => undefined));
        return run;
    }
    async callNow(method, params, bytes) {
        if (this.closed) {
            return failure('other', 'ibisOffice: the host is disconnected');
        }
        if (method !== 'printBegin' && method !== 'printCancel' && !this.capabilities.includes(method)) {
            return failure('other', `ibisOffice: the host has no ${method}`);
        }
        if (method === 'openUrl' && !isAllowedUrl(params.url)) {
            return failure('other', 'ibisOffice: this link cannot be opened');
        }
        let timer;
        const timeout = new Promise((resolve) => {
            timer = setTimeout(() => resolve(failure('network', `ibisOffice: ${method} timed out`)), callTimeoutMs(method, bytes?.byteLength ?? 0) * this.scale);
        });
        try {
            const result = await Promise.race([this.invoke(method, params, bytes), timeout]);
            if (result === null || typeof result !== 'object') {
                return failure('other', `ibisOffice: ${method} returned no result`);
            }
            return result;
        }
        catch (error) {
            // An exception of the host's function is a failure of reason 'other' (the user is shown its message).
            return failure('other', describeError(error));
        }
        finally {
            clearTimeout(timer);
        }
    }
    event(event) {
        if (!this.closed) {
            this.emit(event);
        }
    }
    close() {
        this.closed = true;
    }
}
/** The loader inside the iframe. Returns `null` when the page was not started for a host (`?host=1` is absent). */
export function installHostLoader(win, search, tuning = {}) {
    const params = new URLSearchParams(search);
    const hostFlag = (params.get('host') ?? '').toLowerCase();
    if (!params.has('host') || hostFlag === '0' || hostFlag === 'false' || hostFlag === 'no' || hostFlag === 'off') {
        return null;
    }
    const scale = tuning.timeoutScale ?? 1;
    let resolveSession;
    const session = new Promise((resolve) => (resolveSession = resolve));
    let hooks = null;
    let hooksWaiters = [];
    const whenHooks = () => (hooks ? Promise.resolve(hooks) : new Promise((resolve) => hooksWaiters.push(resolve)));
    let current = null;
    let connected = false;
    let pendingFailure = null;
    let sendError = null;
    /** The handle's operations, for both forms. `destroy` is given by the form. */
    const operations = {
        async load(doc) {
            if (!doc || typeof doc !== 'object' || typeof doc.name !== 'string' || typeof doc.version !== 'string' || !isArrayBuffer(doc.bytes)) {
                throw new Error('ibisOffice: load needs { name, bytes (an ArrayBuffer), version }');
            }
            const h = await whenHooks();
            await h.load({
                name: doc.name,
                bytes: doc.bytes,
                version: doc.version,
                readOnly: doc.readOnly === true,
                readOnlyMessage: typeof doc.readOnlyMessage === 'string' ? doc.readOnlyMessage : undefined,
                bound: doc.bound !== false,
                folderId: typeof doc.folderId === 'string' ? doc.folderId : undefined,
            });
        },
        setReadOnly(readOnly, message) {
            void whenHooks().then((h) => h.setReadOnly(readOnly === true, typeof message === 'string' ? message : undefined));
        },
        notify(notice) {
            const valid = notice && typeof notice.message === 'string' && (notice.level === 'info' || notice.level === 'warn' || notice.level === 'error');
            void whenHooks().then((h) => h.notify(valid ? { level: notice.level, message: notice.message, id: typeof notice.id === 'string' ? notice.id : undefined } : null));
        },
        async snapshot() {
            return (await whenHooks()).snapshot();
        },
    };
    // Unsaved changes: closing the tab (⌘W and Ctrl+W are the browser's, a page does not get them) or leaving the page asks the browser's own question (K0037).
    // K0213 R10: aggregate per document (`fileId`, or `'__primary__'` when omitted) so a clean primary document does not cancel protection for an unsaved secondary tab.
    const PRIMARY_DOC = '__primary__';
    const dirtyDocs = new Set();
    let guardInstalled = false;
    const installUnloadGuard = () => {
        if (guardInstalled) {
            return;
        }
        guardInstalled = true;
        win.addEventListener('beforeunload', (event) => {
            if (dirtyDocs.size > 0 && typeof event.preventDefault === 'function') {
                event.preventDefault();
                event.returnValue = '';
            }
        });
    };
    const noteDirty = (event) => {
        if (event.type === 'dirty') {
            const key = event.fileId ?? PRIMARY_DOC;
            if (event.dirty) {
                dirtyDocs.add(key);
            }
            else {
                dirtyDocs.delete(key);
            }
        }
        else if (event.type === 'documentClosed') {
            dirtyDocs.delete(event.fileId);
        }
        else if (event.type === 'documentChanged') {
            dirtyDocs.delete(PRIMARY_DOC);
        }
    };
    const origin = params.get('origin') ?? '';
    const crossOrigin = origin !== '' && origin !== '*';
    if (!crossOrigin) {
        // ---- same origin: the host calls `connect` with its functions ----
        win.IbisOffice = {
            protocol: IBISOFFICE_HOST_PROTOCOL,
            ready: Promise.resolve(),
            // Direct embedding (the host in this very page): the editor fills the page, so the container is only the host's own handle on it.
            mount(_container, init) {
                return win.IbisOffice.connect(init);
            },
            connect(init) {
                if (connected) {
                    return Promise.reject(new Error('ibisOffice: already connected'));
                }
                connected = true;
                installUnloadGuard();
                let host = init.host;
                let onEvent = init.onEvent;
                let bridge = init.bridge;
                // The functions of the interface, from its one list (K0212: a second list here had left readFile out).
                const capabilities = HOST_METHODS.filter((name) => typeof host?.[name] === 'function');
                const invoke = async (method, p, bytes) => {
                    if (method === 'printBegin' || method === 'printCancel') {
                        bridge?.[method]();
                        return { ok: true };
                    }
                    const fn = host[method];
                    if (!fn) {
                        throw new Error(`no such function: ${method}`);
                    }
                    // The bytes go by reference: no copy, and nothing transferred (the same memory of this world).
                    return fn.call(host, bytes ? { ...p, bytes } : p);
                };
                const invokeStream = async (method, p, deliver, signal) => {
                    const fn = host[method];
                    if (!fn) {
                        throw new Error(`no such function: ${method}`);
                    }
                    return fn.call(host, p.request ?? {}, deliver, signal);
                };
                const options = init.options && typeof init.options === 'object' ? init.options : {};
                current = new Session(options, capabilities, invoke, (event) => { noteDirty(event); onEvent?.(event); }, scale, invokeStream);
                sendError = (message) => onEvent?.({ type: 'error', message });
                resolveSession(current);
                if (pendingFailure !== null) {
                    sendError(pendingFailure);
                }
                const handle = {
                    ...operations,
                    destroy() {
                        // The host's functions are let go, so they do not stay in the iframe's memory.
                        current?.close();
                        current = null;
                        host = undefined;
                        onEvent = undefined;
                        bridge = undefined;
                        sendError = null;
                    },
                };
                return Promise.resolve(handle);
            },
        };
    }
    else {
        // ---- another origin: hello, then one port ----
        win.addEventListener('message', (event) => {
            const data = event.data;
            if (event.origin !== origin || !data || typeof data !== 'object' || data.source !== 'ibisoffice-host' || data.type !== 'connect') {
                return;
            }
            const port = event.ports[0];
            if (!port || connected) {
                return;
            }
            if (data.protocol !== IBISOFFICE_HOST_PROTOCOL) {
                port.postMessage({ type: 'error', message: `ibisOffice: the protocol differs (host ${String(data.protocol)}, ibisOffice ${IBISOFFICE_HOST_PROTOCOL})` });
                return;
            }
            connected = true;
            installUnloadGuard();
            let nextId = 1;
            const waiting = new Map();
            const invoke = (method, p, bytes) => new Promise((resolve, reject) => {
                const id = nextId++;
                waiting.set(id, { resolve, reject });
                // The bytes go with the request, transferred (no copy).
                port.postMessage({ id, method, params: bytes ? { ...p, bytes } : p }, bytes ? [bytes] : []);
            });
            const streaming = new Map();
            const invokeStream = (method, p, deliver, signal) => new Promise((resolve, reject) => {
                const id = nextId++;
                waiting.set(id, { resolve, reject });
                streaming.set(id, deliver);
                const done = () => void streaming.delete(id);
                signal.addEventListener('abort', () => {
                    done();
                    waiting.delete(id);
                    try {
                        port.postMessage({ abort: id });
                    }
                    catch {
                        // A closed port.
                    }
                });
                port.postMessage({ id, method, params: p, stream: true });
            });
            const capabilities = Array.isArray(data.capabilities) ? data.capabilities.filter((name) => typeof name === 'string') : [];
            const options = data.options && typeof data.options === 'object' ? data.options : {};
            current = new Session(options, capabilities, invoke, (e) => {
                noteDirty(e);
                const transfer = e.type === 'download' ? [e.bytes] : [];
                port.postMessage({ event: e }, transfer);
            }, scale, invokeStream);
            sendError = (message) => port.postMessage({ event: { type: 'error', message } });
            port.onmessage = (message) => {
                const m = message.data;
                if (!m || typeof m.id !== 'number') {
                    return;
                }
                if (typeof m.method === 'string') {
                    const id = m.id;
                    const reply = (body, transfer = []) => port.postMessage({ id, ...body }, transfer);
                    const p = m.params ?? {};
                    const run = m.method === 'load'
                        ? operations.load(p)
                        : m.method === 'setReadOnly'
                            ? Promise.resolve(operations.setReadOnly(p.readOnly === true, p.message))
                            : m.method === 'notify'
                                ? Promise.resolve(operations.notify(p.notice ?? null))
                                : m.method === 'snapshot'
                                    ? operations.snapshot()
                                    : m.method === 'destroy'
                                        ? Promise.resolve(void (current?.close(), (current = null), (sendError = null), port.close()))
                                        : Promise.reject(new Error(`no such operation: ${m.method}`));
                    run.then((result) => {
                        const transfer = result && typeof result === 'object' && isArrayBuffer(result.bytes) ? [result.bytes] : [];
                        try {
                            reply({ result }, transfer);
                        }
                        catch {
                            // A closed port after destroy.
                        }
                    }, (error) => {
                        try {
                            reply({ error: { message: describeError(error) } });
                        }
                        catch {
                            // A closed port after destroy.
                        }
                    });
                    return;
                }
                const piece = m.stream;
                if (piece !== undefined) {
                    streaming.get(m.id)?.(piece);
                    return;
                }
                const entry = waiting.get(m.id);
                if (entry) {
                    streaming.delete(m.id);
                    waiting.delete(m.id);
                    if (m.error) {
                        entry.reject(new Error(m.error.message));
                    }
                    else {
                        entry.resolve(m.result);
                    }
                }
            };
            port.postMessage({ type: 'ready' });
            resolveSession(current);
            if (pendingFailure !== null) {
                sendError(pendingFailure);
            }
        });
        // hello: to the page that embeds (the origin named by `origin=` only; never `*`).
        // host-lint-allow: the other-origin form's hello, sent to the origin named by `origin=` only (never `*`)
        win.parent.postMessage({ source: 'ibisoffice', type: 'hello', protocol: IBISOFFICE_HOST_PROTOCOL, capabilities: ['load', 'setReadOnly', 'notify', 'snapshot', 'destroy'] }, origin);
    }
    return {
        session,
        setHooks(h) {
            hooks = h;
            const waiters = hooksWaiters;
            hooksWaiters = [];
            for (const waiter of waiters) {
                waiter(h);
            }
        },
        fail(message) {
            pendingFailure = message;
            sendError?.(message);
        },
    };
}
