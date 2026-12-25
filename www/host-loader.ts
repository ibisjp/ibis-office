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
import {
  HOST_METHODS,
  IBISOFFICE_HOST_PROTOCOL,
  type HostCellValue,
  type HostDocKind,
  type HostDocument,
  type HostFailure,
  type HostNewDocKind,
  type HostTool,
  type HostToolCategory,
  type HostToolResult,
  type IbisOfficeBridgeFunctions,
  type IbisOfficeEvent,
  type IbisOfficeHandle,
  type IbisOfficeHost,
  type IbisOfficeLoader,
  type IbisOfficeMount,
  type IbisOfficeOptions,
} from './ibisoffice-host.js';

/** The editor's operations, set by main.ts when the wasm runs. The handle given to the host waits for them. */
export interface LoaderHooks {
  load(doc: HostDocument): Promise<void>;
  setReadOnly(readOnly: boolean, message?: string): void;
  notify(notice: { level: 'info' | 'warn' | 'error'; message: string; id?: string } | null): void;
  snapshot(): Promise<{ name: string; bytes: ArrayBuffer }>;
  listCommandCategories?(): Promise<HostToolCategory[]>;
  listCommands?(category?: string): Promise<HostTool[]>;
  runCommand?(name: string, argsJson: string): Promise<HostToolResult>;
  newDocument?(kind: HostNewDocKind, name?: string): Promise<void>;
  openBytes?(name: string, bytes: ArrayBuffer): Promise<void>;
  setRange?(sheet: string, ref: string, values: HostCellValue[][]): Promise<HostToolResult>;
  getRangeTsv?(sheet: string, ref: string, format?: 'value' | 'display'): Promise<string>;
  getRange?(sheet: string, ref: string, format?: 'value' | 'display'): Promise<HostCellValue[][]>;
  insertChart?(args: Record<string, unknown>): Promise<HostToolResult>;
  addSlide?(args?: { layout?: string; title?: string; body?: string }): Promise<HostToolResult>;
  insertPicture?(bytes: ArrayBuffer, args?: { fit?: 'slide' | 'page' | 'none'; slideIndex?: number }): Promise<HostToolResult>;
  exportBytes?(kind: HostDocKind): Promise<{ name: string; bytes: ArrayBuffer }>;
}

/** What the editor (Rust) calls: the host's functions as a session. */
export interface HostSession {
  readonly options: IbisOfficeOptions;
  /** The names of the host's functions that exist. */
  readonly capabilities: readonly string[];
  /** Calls a host function (`bytes`: the file's contents for saveFile, saveFileAs and printPdf). Never rejects: a failure is a `HostFailure`. */
  call(method: string, params: Record<string, unknown>, bytes?: ArrayBuffer): Promise<unknown>;
  /** A notice to the host (no answer). */
  event(event: IbisOfficeEvent): void;
  /**
   * K0110: a call that answers in events (`aiStreamChat`). `onEvent` is given `text`, `tool_call`, then one `done` or `error` (and nothing after); a call that cannot be made (the
   * host gave no such function, or is gone) or that ends without `done` is an `error`. Returns what stops it (the host is told to close its connection).
   */
  stream(method: string, params: Record<string, unknown>, onEvent: (event: Record<string, unknown>) => void): () => void;
}

export interface HostLoader {
  /** Resolves when a host connected. */
  readonly session: Promise<HostSession>;
  /** main.ts gives the editor's operations once the wasm runs (the handle's calls wait for it). */
  setHooks(hooks: LoaderHooks): void;
  /** The editor could not start: the host gets an `error` event. */
  fail(message: string): void;
}

/** The part of `window` the loader uses (a fake in the tests). */
/**
 * The options as the editor reads them: `resources.listUrl` (the list of the files fetched on demand) and `resources.fontListUrl` (the list of the fonts) made absolute against `base`
 * (the loader's page), so that a relative address of the host's own server works. Each is decided on its own: one that cannot be made absolute is left out (the editor then uses the
 * public repository's list for it). Nothing else changes.
 */
export function resolveOptionUrls(options: IbisOfficeOptions, base: string): IbisOfficeOptions {
  const resources = options.resources;
  if (resources === undefined) {
    return options;
  }
  const resolve = (value: unknown): string | undefined => {
    if (typeof value !== 'string' || value.trim() === '') {
      return undefined;
    }
    try {
      return new URL(value.trim(), base).href;
    } catch {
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

export interface LoaderWindow {
  parent: { postMessage(message: unknown, targetOrigin: string): void };
  addEventListener(type: 'message', listener: (event: { origin: string; source: unknown; data: unknown; ports: readonly MessagePort[] }) => void): void;
  /** Optional: the tests' fake windows have no such event. */
  addEventListener(type: 'beforeunload', listener: (event: { preventDefault(): void; returnValue: unknown }) => void): void;
  IbisOffice?: IbisOfficeLoader;
}

export interface LoaderTuning {
  /** Multiplies every timeout (the tests make them short). Default 1. */
  timeoutScale?: number;
}

/** Waits until `ready()` is true (the editor window exists, so the editor's operations act); rejects with `message` after `timeoutMs`. */
export async function waitForEditor(ready: () => boolean, message: string, timeoutMs = 60000): Promise<void> {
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
export function isArrayBuffer(value: unknown): value is ArrayBuffer {
  return toString.call(value) === '[object ArrayBuffer]';
}

function describeError(error: unknown): string {
  if (error && typeof (error as { message?: unknown }).message === 'string') {
    return (error as { message: string }).message;
  }
  return String(error);
}

function failure(reason: HostFailure['reason'], message: string): HostFailure {
  return { ok: false, reason, message };
}

/**
 * Whether `url` may be opened by `openUrl`: its scheme (read with `new URL`, not by comparing the start of the string) is https, http
 * or mailto, with no blank or control character in it. The host checks again; the host's check is the one that counts.
 */
export function isAllowedUrl(url: unknown): boolean {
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
  } catch {
    return false;
  }
}

/** How long a call may take, in milliseconds (the design's 60 s, saves 600 s plus 2 s per MB, openFile 120 s). */
export function callTimeoutMs(method: string, byteLength: number): number {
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

type Invoke = (method: string, params: Record<string, unknown>, bytes?: ArrayBuffer) => Promise<unknown>;
/** K0110: a call whose answer is events (`aiStreamChat`); it ends when the host's function does. `signal` is aborted when the user stops. */
type InvokeStream = (method: string, params: Record<string, unknown>, onEvent: (event: Record<string, unknown>) => void, signal: AbortSignal) => Promise<unknown>;

/** One call at a time of each method (a double press of save waits for the first), with a timeout. */
class Session implements HostSession {
  private chains = new Map<string, Promise<unknown>>();
  private closed = false;

  constructor(
    readonly options: IbisOfficeOptions,
    readonly capabilities: readonly string[],
    private invoke: Invoke,
    private emit: (event: IbisOfficeEvent) => void,
    private scale: number,
    private invokeStream: InvokeStream = () => Promise.reject(new Error('no streams')),
  ) {}

  stream(method: string, params: Record<string, unknown>, onEvent: (event: Record<string, unknown>) => void): () => void {
    const controller = new AbortController();
    let ended = false;
    const deliver = (event: Record<string, unknown>): void => {
      if (ended || controller.signal.aborted || !event || typeof event !== 'object') {
        return;
      }
      if (event.type === 'done' || event.type === 'error') {
        ended = true;
      }
      onEvent(event);
    };
    const refuse = (message: string): void => {
      void Promise.resolve().then(() => deliver({ type: 'error', code: 'unavailable', message }));
    };
    if (this.closed) {
      refuse('ibisOffice: the host is disconnected');
    } else if (!this.capabilities.includes(method)) {
      refuse(`ibisOffice: the host has no ${method}`);
    } else {
      this.invokeStream(method, params, deliver, controller.signal).then(
        () => deliver({ type: 'error', code: 'unavailable', message: `ibisOffice: ${method} ended without an answer` }),
        (error) => deliver({ type: 'error', code: 'unavailable', message: describeError(error) }),
      );
    }
    return () => {
      ended = true;
      controller.abort();
    };
  }

  call(method: string, params: Record<string, unknown>, bytes?: ArrayBuffer): Promise<unknown> {
    const previous = this.chains.get(method) ?? Promise.resolve();
    const run = previous.then(() => this.callNow(method, params, bytes));
    this.chains.set(method, run.catch(() => undefined));
    return run;
  }

  private async callNow(method: string, params: Record<string, unknown>, bytes?: ArrayBuffer): Promise<unknown> {
    if (this.closed) {
      return failure('other', 'ibisOffice: the host is disconnected');
    }
    if (method !== 'printBegin' && method !== 'printCancel' && !this.capabilities.includes(method)) {
      return failure('other', `ibisOffice: the host has no ${method}`);
    }
    if (method === 'openUrl' && !isAllowedUrl(params.url)) {
      return failure('other', 'ibisOffice: this link cannot be opened');
    }
    let timer: ReturnType<typeof setTimeout> | undefined;
    const timeout = new Promise<HostFailure>((resolve) => {
      timer = setTimeout(() => resolve(failure('network', `ibisOffice: ${method} timed out`)), callTimeoutMs(method, bytes?.byteLength ?? 0) * this.scale);
    });
    try {
      const result = await Promise.race([this.invoke(method, params, bytes), timeout]);
      if (result === null || typeof result !== 'object') {
        return failure('other', `ibisOffice: ${method} returned no result`);
      }
      return result;
    } catch (error) {
      // An exception of the host's function is a failure of reason 'other' (the user is shown its message).
      return failure('other', describeError(error));
    } finally {
      clearTimeout(timer);
    }
  }

  event(event: IbisOfficeEvent): void {
    if (!this.closed) {
      this.emit(event);
    }
  }

  close(): void {
    this.closed = true;
  }
}

const DEFAULT_COMMAND_TIMEOUT_MS = 60000;
const CHUNK_CELL_THRESHOLD = 4000;
const CHUNK_ROW_BATCH = 200;

function nextMacrotask(): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, 0));
}

function estimatePayloadSize(args: Record<string, unknown>): number {
  let count = 0;
  for (const value of Object.values(args)) {
    if (Array.isArray(value)) {
      if (value.length > 0 && Array.isArray(value[0])) {
        count += value.length * Math.max(1, (value[0] as unknown[]).length);
      } else {
        count += value.length;
      }
    }
  }
  return count;
}

/**
 * Serialises `args` to JSON, yielding on large array payloads so `AbortSignal` and `timeoutMs` can cancel before
 * touching WASM (K0295 R32 / T17-T19). Small payloads serialize synchronously without timer overhead.
 */
async function serializeArgsCooperatively(
  args: Record<string, unknown>,
  deadline: number,
  signal?: AbortSignal,
): Promise<{ ok: true; json: string } | { ok: false; result: HostToolResult }> {
  const aborted = (): { ok: false; result: HostToolResult } => ({
    ok: false,
    result: { ok: false, error: { code: 'aborted', message: 'The command was aborted', partialChanges: false } },
  });
  const timedOut = (): { ok: false; result: HostToolResult } => ({
    ok: false,
    result: { ok: false, error: { code: 'timeout', message: 'The command timed out', partialChanges: false } },
  });
  if (signal?.aborted) {
    return aborted();
  }
  if (Date.now() >= deadline) {
    return timedOut();
  }
  const size = estimatePayloadSize(args);
  if (size <= CHUNK_CELL_THRESHOLD) {
    return { ok: true, json: JSON.stringify(args) };
  }
  await nextMacrotask();
  if (signal?.aborted) {
    return aborted();
  }
  if (Date.now() >= deadline) {
    return timedOut();
  }
  const entries = Object.entries(args);
  const parts: string[] = [];
  for (const [key, value] of entries) {
    if (value === undefined) {
      continue;
    }
    const encodedKey = JSON.stringify(key);
    if (Array.isArray(value) && value.length > CHUNK_ROW_BATCH) {
      const items: string[] = [];
      for (let i = 0; i < value.length; i += CHUNK_ROW_BATCH) {
        if (signal?.aborted) {
          return aborted();
        }
        if (Date.now() >= deadline) {
          return timedOut();
        }
        const end = Math.min(i + CHUNK_ROW_BATCH, value.length);
        for (let j = i; j < end; j++) {
          items.push(JSON.stringify(value[j]));
        }
        await nextMacrotask();
      }
      parts.push(`${encodedKey}:[${items.join(',')}]`);
    } else {
      parts.push(`${encodedKey}:${JSON.stringify(value)}`);
    }
  }
  if (signal?.aborted) {
    return aborted();
  }
  if (Date.now() >= deadline) {
    return timedOut();
  }
  return { ok: true, json: `{${parts.join(',')}}` };
}

/** The loader inside the iframe. Returns `null` when the page was not started for a host (`?host=1` is absent). */
export function installHostLoader(win: LoaderWindow, search: string, tuning: LoaderTuning = {}): HostLoader | null {
  const params = new URLSearchParams(search);
  const hostFlag = (params.get('host') ?? '').toLowerCase();
  if (!params.has('host') || hostFlag === '0' || hostFlag === 'false' || hostFlag === 'no' || hostFlag === 'off') {
    return null;
  }
  const scale = tuning.timeoutScale ?? 1;
  let resolveSession!: (session: HostSession) => void;
  const session = new Promise<HostSession>((resolve) => (resolveSession = resolve));

  let hooks: LoaderHooks | null = null;
  let hooksWaiters: ((hooks: LoaderHooks) => void)[] = [];
  const whenHooks = (): Promise<LoaderHooks> => (hooks ? Promise.resolve(hooks) : new Promise((resolve) => hooksWaiters.push(resolve)));
  let current: Session | null = null;
  let connected = false;
  let pendingFailure: string | null = null;
  let sendError: ((message: string) => void) | null = null;

  let commandTail: Promise<unknown> = Promise.resolve();
  const enqueueCommand = <T>(run: () => Promise<T>): Promise<T> => {
    const next = commandTail.then(run, run);
    commandTail = next.then(
      () => undefined,
      () => undefined,
    );
    return next;
  };

  /** The handle's operations, for both forms. `destroy` is given by the form. */
  const operations = {
    async load(doc: HostDocument): Promise<void> {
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
    setReadOnly(readOnly: boolean, message?: string): void {
      void whenHooks().then((h) => h.setReadOnly(readOnly === true, typeof message === 'string' ? message : undefined));
    },
    notify(notice: { level: 'info' | 'warn' | 'error'; message: string; id?: string } | null): void {
      const valid = notice && typeof notice.message === 'string' && (notice.level === 'info' || notice.level === 'warn' || notice.level === 'error');
      void whenHooks().then((h) => h.notify(valid ? { level: notice.level, message: notice.message, id: typeof notice.id === 'string' ? notice.id : undefined } : null));
    },
    async snapshot(): Promise<{ name: string; bytes: ArrayBuffer }> {
      return (await whenHooks()).snapshot();
    },
    async listCommandCategories(): Promise<HostToolCategory[]> {
      const h = await whenHooks();
      if (!h.listCommandCategories) {
        throw new Error('ibisOffice: listCommandCategories is not available');
      }
      return h.listCommandCategories();
    },
    async listCommands(category?: string): Promise<HostTool[]> {
      const h = await whenHooks();
      if (!h.listCommands) {
        throw new Error('ibisOffice: listCommands is not available');
      }
      return h.listCommands(typeof category === 'string' ? category : undefined);
    },
    runCommand(name: string, args?: Record<string, unknown>, options?: { signal?: AbortSignal; timeoutMs?: number }): Promise<HostToolResult> {
      const signal = options?.signal;
      if (signal?.aborted) {
        return Promise.resolve({ ok: false, error: { code: 'aborted', message: 'The command was aborted', partialChanges: false } });
      }
      const timeoutMs = typeof options?.timeoutMs === 'number' && options.timeoutMs > 0 ? options.timeoutMs : DEFAULT_COMMAND_TIMEOUT_MS;
      const deadline = Date.now() + timeoutMs;
      return enqueueCommand(async () => {
        if (signal?.aborted) {
          return { ok: false, error: { code: 'aborted', message: 'The command was aborted', partialChanges: false } };
        }
        if (Date.now() >= deadline) {
          return { ok: false, error: { code: 'timeout', message: `The command timed out after ${timeoutMs} ms`, partialChanges: false } };
        }
        const h = await whenHooks();
        if (!h.runCommand) {
          return { ok: false, error: { code: 'internal', message: 'ibisOffice: runCommand is not available' } };
        }
        const payload = args && typeof args === 'object' ? args : {};
        const encoded = await serializeArgsCooperatively(payload, deadline, signal);
        if (!encoded.ok) {
          return encoded.result;
        }
        return h.runCommand(typeof name === 'string' ? name : '', encoded.json);
      });
    },
    newDocument(kind: HostNewDocKind, name?: string): Promise<void> {
      return enqueueCommand(async () => {
        const h = await whenHooks();
        if (!h.newDocument) {
          throw new Error('ibisOffice: newDocument is not available');
        }
        return h.newDocument(kind, typeof name === 'string' ? name : undefined);
      });
    },
    openBytes(name: string, bytes: ArrayBuffer): Promise<void> {
      if (typeof name !== 'string' || !isArrayBuffer(bytes)) {
        return Promise.reject(new Error('ibisOffice: openBytes needs (name: string, bytes: ArrayBuffer)'));
      }
      return enqueueCommand(async () => {
        const h = await whenHooks();
        if (!h.openBytes) {
          throw new Error('ibisOffice: openBytes is not available');
        }
        return h.openBytes(name, bytes);
      });
    },
    setRange(sheet: string, ref: string, values: HostCellValue[][]): Promise<HostToolResult> {
      return enqueueCommand(async () => {
        const h = await whenHooks();
        if (!h.setRange) {
          return { ok: false, error: { code: 'internal', message: 'ibisOffice: setRange is not available' } };
        }
        return h.setRange(sheet, ref, values);
      });
    },
    getRangeTsv(sheet: string, ref: string, options?: { format?: 'value' | 'display' }): Promise<string> {
      return enqueueCommand(async () => {
        const h = await whenHooks();
        if (!h.getRangeTsv) {
          throw new Error('ibisOffice: getRangeTsv is not available');
        }
        return h.getRangeTsv(sheet, ref, options?.format);
      });
    },
    getRange(sheet: string, ref: string, options?: { format?: 'value' | 'display' }): Promise<HostCellValue[][]> {
      return enqueueCommand(async () => {
        const h = await whenHooks();
        if (!h.getRange) {
          throw new Error('ibisOffice: getRange is not available');
        }
        return h.getRange(sheet, ref, options?.format);
      });
    },
    insertChart(args: Record<string, unknown>): Promise<HostToolResult> {
      return enqueueCommand(async () => {
        const h = await whenHooks();
        if (!h.insertChart) {
          return { ok: false, error: { code: 'internal', message: 'ibisOffice: insertChart is not available' } };
        }
        return h.insertChart(args && typeof args === 'object' ? args : {});
      });
    },
    addSlide(args?: { layout?: string; title?: string; body?: string }): Promise<HostToolResult> {
      return enqueueCommand(async () => {
        const h = await whenHooks();
        if (!h.addSlide) {
          return { ok: false, error: { code: 'internal', message: 'ibisOffice: addSlide is not available' } };
        }
        return h.addSlide(args);
      });
    },
    insertPicture(bytes: ArrayBuffer, args?: { fit?: 'slide' | 'page' | 'none'; slideIndex?: number }): Promise<HostToolResult> {
      if (!isArrayBuffer(bytes)) {
        return Promise.resolve({ ok: false, error: { code: 'invalid_argument', message: 'ibisOffice: insertPicture needs an ArrayBuffer' } });
      }
      return enqueueCommand(async () => {
        const h = await whenHooks();
        if (!h.insertPicture) {
          return { ok: false, error: { code: 'internal', message: 'ibisOffice: insertPicture is not available' } };
        }
        return h.insertPicture(bytes, args);
      });
    },
    exportBytes(kind: HostDocKind): Promise<{ name: string; bytes: ArrayBuffer }> {
      return enqueueCommand(async () => {
        const h = await whenHooks();
        if (!h.exportBytes) {
          throw new Error('ibisOffice: exportBytes is not available');
        }
        return h.exportBytes(kind);
      });
    },
  };

  // Unsaved changes: closing the tab (⌘W and Ctrl+W are the browser's, a page does not get them) or leaving the page asks the browser's own question (K0037).
  // K0213 R10: aggregate per document (`fileId`, or `'__primary__'` when omitted) so a clean primary document does not cancel protection for an unsaved secondary tab.
  const PRIMARY_DOC = '__primary__';
  const dirtyDocs = new Set<string>();
  let guardInstalled = false;
  const installUnloadGuard = (): void => {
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
  const noteDirty = (event: IbisOfficeEvent): void => {
    if (event.type === 'dirty') {
      const key = event.fileId ?? PRIMARY_DOC;
      if (event.dirty) {
        dirtyDocs.add(key);
      } else {
        dirtyDocs.delete(key);
      }
    } else if (event.type === 'documentClosed') {
      dirtyDocs.delete(event.fileId);
    } else if (event.type === 'documentChanged') {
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
      mount(_container: unknown, init: IbisOfficeMount): Promise<IbisOfficeHandle> {
        return (win.IbisOffice as IbisOfficeLoader).connect(init);
      },
      connect(init: IbisOfficeMount & { bridge?: IbisOfficeBridgeFunctions }): Promise<IbisOfficeHandle> {
        if (connected) {
          return Promise.reject(new Error('ibisOffice: already connected'));
        }
        connected = true;
        installUnloadGuard();
        let host: IbisOfficeHost | undefined = init.host;
        let onEvent = init.onEvent;
        let bridge = init.bridge;
        // The functions of the interface, from its one list (K0212: a second list here had left readFile out).
        const capabilities = HOST_METHODS.filter((name) => typeof host?.[name] === 'function');
        const invoke: Invoke = async (method, p, bytes) => {
          if (method === 'printBegin' || method === 'printCancel') {
            bridge?.[method]();
            return { ok: true };
          }
          const fn = (host as unknown as Record<string, ((req: unknown) => Promise<unknown>) | undefined>)[method];
          if (!fn) {
            throw new Error(`no such function: ${method}`);
          }
          // The bytes go by reference: no copy, and nothing transferred (the same memory of this world).
          return fn.call(host, bytes ? { ...p, bytes } : p);
        };
        const invokeStream: InvokeStream = async (method, p, deliver, signal) => {
          const fn = (host as unknown as Record<string, ((request: unknown, onEvent: (e: unknown) => void, signal: AbortSignal) => Promise<unknown>) | undefined>)[method];
          if (!fn) {
            throw new Error(`no such function: ${method}`);
          }
          return fn.call(host, p.request ?? {}, deliver as (e: unknown) => void, signal);
        };
        const options = init.options && typeof init.options === 'object' ? init.options : {};
        current = new Session(options, capabilities, invoke, (event) => { noteDirty(event); onEvent?.(event); }, scale, invokeStream);
        sendError = (message) => onEvent?.({ type: 'error', message });
        resolveSession(current);
        if (pendingFailure !== null) {
          sendError(pendingFailure);
        }
        let destroyed = false;
        const guard = <T>(fn: () => Promise<T>): Promise<T> => (destroyed ? Promise.reject(new Error('ibisOffice: destroyed')) : fn());
        const handle: IbisOfficeHandle = {
          load: (doc) => guard(() => operations.load(doc)),
          setReadOnly: (readOnly, message) => {
            if (!destroyed) {
              operations.setReadOnly(readOnly, message);
            }
          },
          notify: (notice) => {
            if (!destroyed) {
              operations.notify(notice);
            }
          },
          snapshot: () => guard(() => operations.snapshot()),
          listCommandCategories: () => guard(() => operations.listCommandCategories()),
          listCommands: (category) => guard(() => operations.listCommands(category)),
          runCommand: (name, args, options) => guard(() => operations.runCommand(name, args, options)),
          newDocument: (kind, name) => guard(() => operations.newDocument(kind, name)),
          openBytes: (name, bytes) => guard(() => operations.openBytes(name, bytes)),
          setRange: (sheet, ref, values) => guard(() => operations.setRange(sheet, ref, values)),
          getRangeTsv: (sheet, ref, options) => guard(() => operations.getRangeTsv(sheet, ref, options)),
          getRange: (sheet, ref, options) => guard(() => operations.getRange(sheet, ref, options)),
          insertChart: (args) => guard(() => operations.insertChart(args)),
          addSlide: (args) => guard(() => operations.addSlide(args)),
          insertPicture: (bytes, args) => guard(() => operations.insertPicture(bytes, args)),
          exportBytes: (kind) => guard(() => operations.exportBytes(kind)),
          destroy(): void {
            // The host's functions are let go, so they do not stay in the iframe's memory.
            destroyed = true;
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
  } else {
    // ---- another origin: hello, then one port ----
    win.addEventListener('message', (event) => {
      const data = event.data as { source?: string; type?: string; protocol?: number; options?: IbisOfficeOptions; capabilities?: string[] } | null;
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
      const waiting = new Map<number, { resolve(value: unknown): void; reject(error: Error): void }>();
      const invoke: Invoke = (method, p, bytes) =>
        new Promise((resolve, reject) => {
          const id = nextId++;
          waiting.set(id, { resolve, reject });
          // The bytes go with the request, transferred (no copy).
          port.postMessage({ id, method, params: bytes ? { ...p, bytes } : p }, bytes ? [bytes] : []);
        });
      const streaming = new Map<number, (event: Record<string, unknown>) => void>();
      const invokeStream: InvokeStream = (method, p, deliver, signal) =>
        new Promise((resolve, reject) => {
          const id = nextId++;
          waiting.set(id, { resolve, reject });
          streaming.set(id, deliver);
          const done = (): void => void streaming.delete(id);
          signal.addEventListener('abort', () => {
            done();
            waiting.delete(id);
            try {
              port.postMessage({ abort: id });
            } catch {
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
      const commandControllers = new Map<number, AbortController>();
      port.onmessage = (message: MessageEvent) => {
        const m = message.data as { id?: number; abortCommand?: number; method?: string; params?: Record<string, unknown>; result?: unknown; error?: { message: string } } | null;
        if (!m) {
          return;
        }
        if (typeof m.abortCommand === 'number') {
          commandControllers.get(m.abortCommand)?.abort();
          commandControllers.delete(m.abortCommand);
          return;
        }
        if (typeof m.id !== 'number') {
          return;
        }
        if (typeof m.method === 'string') {
          const id = m.id;
          const reply = (body: { result?: unknown; error?: { message: string } }, transfer: Transferable[] = []): void => port.postMessage({ id, ...body }, transfer);
          const p = m.params ?? {};
          let run: Promise<unknown>;
          switch (m.method) {
            case 'load':
              run = operations.load(p as unknown as HostDocument);
              break;
            case 'setReadOnly':
              run = Promise.resolve(operations.setReadOnly(p.readOnly === true, p.message as string | undefined));
              break;
            case 'notify':
              run = Promise.resolve(operations.notify((p.notice as never) ?? null));
              break;
            case 'snapshot':
              run = operations.snapshot();
              break;
            case 'listCommandCategories':
              run = operations.listCommandCategories();
              break;
            case 'listCommands':
              run = operations.listCommands(typeof p.category === 'string' ? p.category : undefined);
              break;
            case 'runCommand': {
              const controller = new AbortController();
              commandControllers.set(id, controller);
              run = operations
                .runCommand(
                  typeof p.name === 'string' ? p.name : '',
                  (p.args as Record<string, unknown> | undefined) ?? {},
                  { signal: controller.signal, timeoutMs: typeof p.timeoutMs === 'number' ? p.timeoutMs : undefined },
                )
                .finally(() => void commandControllers.delete(id));
              break;
            }
            case 'newDocument':
              run = operations.newDocument(p.kind as HostNewDocKind, typeof p.name === 'string' ? p.name : undefined);
              break;
            case 'openBytes':
              run = operations.openBytes(p.name as string, p.bytes as ArrayBuffer);
              break;
            case 'setRange':
              run = operations.setRange(p.sheet as string, p.ref as string, p.values as HostCellValue[][]);
              break;
            case 'getRangeTsv':
              run = operations.getRangeTsv(p.sheet as string, p.ref as string, typeof p.format === 'string' ? { format: p.format as 'value' | 'display' } : undefined);
              break;
            case 'getRange':
              run = operations.getRange(p.sheet as string, p.ref as string, typeof p.format === 'string' ? { format: p.format as 'value' | 'display' } : undefined);
              break;
            case 'insertChart':
              run = operations.insertChart((p.args as Record<string, unknown> | undefined) ?? {});
              break;
            case 'addSlide':
              run = operations.addSlide(p.args as { layout?: string; title?: string; body?: string } | undefined);
              break;
            case 'insertPicture':
              run = operations.insertPicture(p.bytes as ArrayBuffer, p.args as { fit?: 'slide' | 'page' | 'none'; slideIndex?: number } | undefined);
              break;
            case 'exportBytes':
              run = operations.exportBytes(p.kind as HostDocKind);
              break;
            case 'destroy':
              for (const controller of commandControllers.values()) {
                controller.abort();
              }
              commandControllers.clear();
              run = Promise.resolve(void (current?.close(), (current = null), (sendError = null), port.close()));
              break;
            default:
              run = Promise.reject(new Error(`no such operation: ${m.method}`));
              break;
          }
          run.then(
            (result) => {
              const transfer = result && typeof result === 'object' && isArrayBuffer((result as { bytes?: unknown }).bytes) ? [(result as { bytes: ArrayBuffer }).bytes] : [];
              try {
                reply({ result }, transfer);
              } catch {
                // A closed port after destroy.
              }
            },
            (error) => {
              try {
                reply({ error: { message: describeError(error) } });
              } catch {
                // A closed port after destroy.
              }
            },
          );
          return;
        }
        const piece = (m as { stream?: unknown }).stream;
        if (piece !== undefined) {
          streaming.get(m.id)?.(piece as Record<string, unknown>);
          return;
        }
        const entry = waiting.get(m.id);
        if (entry) {
          streaming.delete(m.id);
          waiting.delete(m.id);
          if (m.error) {
            entry.reject(new Error(m.error.message));
          } else {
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
    win.parent.postMessage(
      {
        source: 'ibisoffice',
        type: 'hello',
        protocol: IBISOFFICE_HOST_PROTOCOL,
        capabilities: [
          'load',
          'setReadOnly',
          'notify',
          'snapshot',
          'destroy',
          'listCommandCategories',
          'listCommands',
          'runCommand',
          'newDocument',
          'openBytes',
          'setRange',
          'getRangeTsv',
          'getRange',
          'insertChart',
          'addSlide',
          'insertPicture',
          'exportBytes',
        ],
      },
      origin,
    );
  }

  return {
    session,
    setHooks(h: LoaderHooks): void {
      hooks = h;
      const waiters = hooksWaiters;
      hooksWaiters = [];
      for (const waiter of waiters) {
        waiter(h);
      }
    },
    fail(message: string): void {
      pendingFailure = message;
      sendError?.(message);
    },
  };
}
