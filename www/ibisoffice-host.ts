// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//
// The host side of embedding ibisOffice: the types of the interface between the page that embeds the editor (the "host")
// and ibisOffice, and the bridge (`attachIframe`) a host uses to connect an iframe that runs ibisOffice.
// scripts/build-web.sh compiles this file to ibisoffice-host.js and ibisoffice-host.d.ts, which ship in the Web archive.
// The loader inside the iframe (host-loader.ts, main.ts) speaks the other half of the protocol.
// See publish/docs/web-embedding.md.
//
// This file knows nothing of any one host: the host is whatever page implements `IbisOfficeHost`.

/** The version of the agreement between the host and ibisOffice. ibisOffice refuses a connection whose version differs. */
export const IBISOFFICE_HOST_PROTOCOL = 1 as const;

// ---------- Options (host -> ibisOffice) ----------

export interface IbisOfficeOptions {
  /** The display language: one of the 20 (the code of ibisOffice's languages) or 'auto' (the browser's, the default). A language the page does not hold is fetched (`i18n/<code>.tsv`). */
  locale?: 'en' | 'ja' | 'id' | 'de' | 'es' | 'fr' | 'it' | 'nl' | 'pl' | 'pt' | 'ru' | 'vi' | 'tr' | 'he' | 'ar' | 'hi' | 'th' | 'zh-Hans' | 'zh-Hant' | 'ko' | 'auto';
  /** The colour scheme. Default 'auto' (the OS's). */
  theme?: 'light' | 'dark' | 'auto';
  /** The menu bar, the toolbar, the close button and the like. */
  ui?: {
    menuBar?: boolean; // default true
    toolBar?: boolean; // default true
    closeButton?: boolean; // default false. Pressed, it sends the closeRequested event.
    downloadButton?: boolean; // default false. Pressed, it sends the download event (the existing ?download=1).
    fontSetupPrompt?: boolean; // default true (the existing ?fd)
    startWindow?: boolean; // default true. false: no start view (スタート画面) while there is no document (the window is blank until load), and no start window item in the menus.
  };
  /** Narrows the features down. An item left out is true (usable). */
  features?: {
    /** Show 'open from local storage' and 'save to local (download)'. */
    localFiles?: boolean;
    /** Printing. Usable only when the host gives printPdf (the bridge gives a default). */
    print?: boolean;
    /** Export (saved to the host's storage with saveFileAs). false: all off. An array: only those formats (e.g. ['pdf']). */
    export?: boolean | string[];
    /**
     * Where an export and a conversion (PDF, the document's other formats, HTML, a JTD's docx and HTML, a drawing's edited copy) goes:
     * 'host': the host's storage only (the file window of `listFolder` and `saveFileAs`, without 「ローカルに保存」);
     * 'local': the user's computer only (a download, with no file window; `beforeLocalSave` is asked first when the host has it);
     * 'both': the file window, which also has 「ローカルに保存」.
     * Not given: what `localFiles` has always made of it: on (the default) 'both', off 'host'. A host that gave no `saveFileAs` (or no `listFolder`) cannot store an export:
     * it is downloaded, whatever this says. File > コピーを作成 and the Download button do not follow it.
     */
    exportDestination?: 'both' | 'host' | 'local';
    /** Opening links to the outside. */
    openLinks?: boolean;
    /** Downloading the extra fonts (the setup). */
    fontDownload?: boolean;
  };
  /** Auto save. 0 or absent: off. On, saveFile is called with trigger 'auto' this many seconds after a change. */
  autoSaveSeconds?: number;
  /** A watermark drawn over the document. Not saved in the document's file. */
  watermark?: { text: string; opacity?: number /* 0 to 1, default 0.12 */; includeInPrint?: boolean /* default true */ };
  /** The user who works (the author of comments and tracked changes, the status display). */
  user?: { id?: string; name: string };
  /** Where 'source code (AGPL)...' of the help goes: the source of a modified version that is served (AGPL section 13). Default: the ibisOffice project's page. */
  sourceUrl?: string;
  /**
   * The files ibisOffice fetches when it needs them (the sounds of the slide transitions: `resource-list.txt`; the fonts: `font-list.txt`). Absent: the public repository's lists. The host may serve the lists and
   * the files itself (a company's own server; ibisWorks).
   */
  resources?: {
    /**
     * The address of `resource-list.txt`: https, or a loopback address (http://127.0.0.1, http://localhost); a relative address is resolved against the page of the loader. The list's own lines
     * may give a file's `url` (and `license_url`) relative too, against the list's address (`sounds/a/a.ogg`, `/office/sounds/a/a.ogg`).
     */
    listUrl?: string;
    /**
     * The address of `font-list.txt` (the fonts セットアップ offers to download, and the font the PDF falls back to): https, or a loopback address (http://127.0.0.1, http://localhost); a
     * relative address is resolved against the page of the loader. The list's own lines give a font file's `url` (and `license_url`), relative too against the list's address
     * (`fonts/a/a.ttf`, `/office/fonts/a/a.ttf`). Absent, or not an address the editor may fetch: the public repository's list. `features.fontDownload: false` still turns the downloads off.
     */
    fontListUrl?: string;
  };
  /** The host's start view: a page that runs ibisOffice with no document (its 'Open...' is the host's file window). The logo at the left end of the menu bar opens it in a new tab (through openUrl). Absent: the logo does nothing. */
  startUrl?: string;
}

// ---------- The document (host -> ibisOffice) ----------

export interface HostDocument {
  /** The file name, with its extension. */
  name: string;
  /** The file's contents. */
  bytes: ArrayBuffer;
  /** The version of these contents. ibisOffice does not look inside; it hands it back as the next saveFile / renameFile's baseVersion. */
  version: string;
  /** Open read-only. */
  readOnly?: boolean;
  /** The text of the information bar when read-only (the host decides the language). */
  readOnlyMessage?: string;
  /** Whether the document is tied to the host's file. false (default true): opened as a local document. */
  bound?: boolean;
  /**
   * The id of the folder the file is in. Optional: the file window (open, save as, export) starts in that folder (without it, in the folder used
   * last in this run, else the top). ibisOffice does not look inside; it hands it back as `folderId` of `listFolder`.
   */
  folderId?: string;
}

// ---------- What the host implements (ibisOffice -> host) ----------

export type HostErrorReason =
  | 'locked' // somebody else is editing it
  | 'conflict' // somebody else saved first (the version is old)
  | 'readOnly' // a read-only document
  | 'noPermission'
  | 'notFound' // deleted or moved
  | 'exists' // a file of that name exists
  | 'tooLarge'
  | 'unauthorized' // the session expired
  | 'network' // cannot communicate
  | 'other';

export interface HostFailure {
  ok: false;
  reason: HostErrorReason;
  /** The text shown to the user (the host decides the language). Absent: ibisOffice's own. */
  message?: string;
  /** Lead the user to 'save as'. Absent: true for locked/conflict/readOnly/notFound/noPermission. */
  offerSaveAs?: boolean;
}

export interface HostFolderRef {
  id: string;
  name: string;
}

/**
 * The kind of a root (what `listFolder(null)` returns). ibisOffice uses it for the icon only and keeps the order the host gave; what a kind
 * means is the host's. 'personal': one's own; 'shared': what all share; 'joined': a container of the places one takes part in (it need not
 * be a real folder); 'pinned': favourites; 'other': anything else (an unknown value is read as 'other').
 */
export type HostRootKind = 'personal' | 'shared' | 'joined' | 'pinned' | 'other';

export interface HostFolder {
  id: string;
  name: string;
  /** Whether it has sub folders (the tree's expand mark). */
  hasSubFolders: boolean;
  /** Whether a file can be saved in this folder. */
  canWrite: boolean;
  /** On the roots (the folders of listFolder(null)): their kind. Absent on an ordinary folder. */
  rootKind?: HostRootKind;
}

/** A recently opened file as the host keeps it. */
export interface HostRecentFile {
  /** The file name shown (with its extension: the icon is chosen from it). */
  name: string;
  /** The address of the page that opens the file (what `getFileLocation` gave). */
  url: string;
}

export interface HostFileEntry {
  id: string;
  name: string;
  /** Bytes. */
  size: number;
  /** ISO 8601. */
  updatedAt: string;
  /** The display name of who updated it. */
  updatedBy?: string;
}

export interface HostFolderListing {
  /** The folder seen; null when folderId is null (the top). */
  folder: (HostFolder & { path: HostFolderRef[] }) | null;
  /** The sub folders of this call's page, when include.folders. */
  folders: HostFolder[];
  /** The files of this call's page, when include.files. */
  files: HostFileEntry[];
  /** When there is more: the value for the next page. ibisOffice does not look inside; it passes it as the next cursor. */
  nextCursor?: string;
  /**
   * A continuation that takes the host long to make (a slow calculation). ibisOffice does not use it by itself: it shows 続きの表示 at the
   * end of the tree's node and of the list, and asks (the same folderId, cursor = this value) only when the user presses it. The host returns
   * what is quick first and leaves the rest behind this value. With nextCursor too, ibisOffice takes nextCursor to its end first.
   */
  deferredCursor?: string;
}

/**
 * The functions of a storage SaaS that ibisOffice uses, as a type (K0041). Whatever the SaaS (its web API, its sign-in, its permissions, how
 * its folders are made, what is slow) is the host adapter's business; ibisOffice sees only this. `IbisOfficeHost` is this and the rest.
 *
 * What an adapter keeps to:
 * - listFolder: folderId null is the list of roots (each with rootKind), a root's children are asked with the root's id. ids and cursors are
 *   opaque strings of up to 255 characters. The order is the host's. path starts with the root the folder belongs to. canWrite is true only
 *   where saving is possible. A page is at most `limit` items. deferredCursor is the slow continuation, nextCursor the quick one.
 * - checkSaveTarget (optional): answers without the paged list. Without it, ibisOffice reads the rest of the pages of the folder and looks
 *   for the same name there.
 * - saveFileAs: the host judges conflicts and holds the locks; a failure is a HostFailure with its reason.
 * The smallest one (a SaaS where a folder is chosen and a file saved) is listFolder and saveFileAs. ibisOffice turns on what is given.
 */
export type HostStorage = Pick<
  IbisOfficeHost,
  | 'listFolder'
  | 'checkSaveTarget'
  | 'openFile'
  | 'readFile'
  | 'saveFile'
  | 'saveFileAs'
  | 'renameFile'
  | 'getFileLocation'
  | 'lockFile'
  | 'releaseFile'
  | 'deleteFile'
  | 'listRecentFiles'
  | 'addRecentFile'
>;

export interface IbisOfficeHost {
  /**
   * One page of the children of a folder (null: the top). Used by the file window (open, save as, export).
   * There can be hundreds of thousands of folders, so ibisOffice never takes them all: the tree's node, when opened, takes only the
   * sub folders of that folder; the right list takes only the folder chosen. Taken in pages with cursor and limit.
   * A host without it gets no file window: the local file picker and the download are used as before.
   */
  listFolder?(req: {
    folderId: string | null;
    /** 'ai' (K0212): the AIアシスタント's folder tools list the document's folder, a sub folder at a time (at most 200 calls for one tool call). */
    purpose: 'open' | 'saveAs' | 'export' | 'ai';
    include: { folders: boolean; files: boolean };
    /** The extensions (lower case, no dot) of the files listed. Absent: all. */
    extensions?: string[];
    cursor?: string;
    /** The most items of a page (the host may give fewer). ibisOffice passes 200. */
    limit: number;
  }): Promise<HostFolderListing | HostFailure>;

  /**
   * Before save as / export: whether the folder can be written and whether a file of that name is there. Optional: a host whose list is
   * paged can answer without it being read to the end. Without it ibisOffice reads the remaining pages of the folder and compares the names.
   */
  checkSaveTarget?(req: {
    folderId: string;
    name: string;
    purpose: 'saveAs' | 'export';
  }): Promise<{ ok: true; canWrite: boolean; existing?: { id: string; name: string } } | HostFailure>;

  /** A file was chosen in the file window. The host opens it (closes the current document, moves the lock, and gives the new document with load). */
  openFile?(req: { fileId: string }): Promise<{ ok: true } | HostFailure>;

  /**
   * K0212: the contents of a file, only read: the open document is not replaced, no lock moves and nothing is written. Used by the AIアシスタント's folder tools
   * (`app_list_folder_files`, `app_get_folder_file`) on the files of the folder of the open document (`load`'s `folderId`), with `listFolder({ purpose: 'ai' })`.
   * A file larger than `maxBytes` (4 MiB) is refused with `tooLarge` without being sent. The host judges the user's permission as for opening it (`noPermission`).
   * ibisOffice waits 30 s. What it reads is not kept after the tool call, and the AI is told only the paths from the document's folder and the text (no id, no folder's name, no person).
   * Without it (or without listFolder) the folder tools answer that the folder cannot be read.
   */
  readFile?(req: { fileId: string; maxBytes: number; purpose: 'ai' }): Promise<{ ok: true; bytes: ArrayBuffer } | HostFailure>;

  /** Save (Ctrl+S). bytes: the contents with the edits, in the file's own format. fileId omitted: the primary loaded document (backward compatible, K0213 D10). */
  saveFile?(req: { fileId?: string; bytes: ArrayBuffer; baseVersion: string; trigger: 'user' | 'auto' | 'close' }): Promise<{ ok: true; version: string } | HostFailure>;

  /**
   * Save as, export, make a copy, or create a new document (K0213 D17): a new file in a folder of the host (overwriteFileId: over that file; never passed for kind 'new').
   * kind 'saveAs': on success the document is tied to the new file (replaced by the returned file / version).
   * 'export', 'copy', and 'new': the existing document's tie does not change.
   */
  saveFileAs?(req: {
    kind: 'saveAs' | 'export' | 'copy' | 'new';
    folderId: string;
    name: string;
    bytes: ArrayBuffer;
    overwriteFileId?: string;
  }): Promise<{ ok: true; file: { id: string; name: string }; version: string } | HostFailure>;

  /** Rename (the extension does not change). On success the new name and version. fileId omitted: the primary loaded document (K0213 D10). */
  renameFile?(req: { fileId?: string; name: string; baseVersion: string }): Promise<{ ok: true; name: string; version: string } | HostFailure>;

  /** 'Get the path': a URL (or a string for the place) the host decides. ibisOffice only copies it to the clipboard. fileId omitted: the primary loaded document (K0213 D10). */
  getFileLocation?(req?: { fileId?: string }): Promise<{ ok: true; url: string } | HostFailure>;

  /** K0213 D18: acquire an edit lock for a secondary document added in the same page (does not alter `openFile`). */
  lockFile?(req: { fileId: string }): Promise<{ ok: true; version: string } | HostFailure>;

  /** K0213 D18: release the edit lock for a secondary document when its tab closes. */
  releaseFile?(req: { fileId: string }): Promise<{ ok: true } | HostFailure>;

  /** K0213 D21: optional safe deletion of a blank file ibisOffice created with `kind: 'new'` and never saved (`ifVersion` must match). */
  deleteFile?(req: { fileId: string; ifVersion: string }): Promise<{ ok: true } | HostFailure>;

  /**
   * The files opened lately, newest first (ファイル > 最近使ったファイル; ibisOffice shows at most 20). The host keeps them wherever it decides (ibisWorks: the browser's
   * localStorage). A line opens through the host's `openUrl` with the file's `url`, so the host gives the address of the page that opens the file.
   */
  listRecentFiles?(): Promise<{ ok: true; files: HostRecentFile[] } | HostFailure>;

  /**
   * A file was opened (or saved under a new name) in the editor: the host puts it first in its list. `url` is what `getFileLocation` returned for it; the same `url` is not listed
   * twice. Called only when the host also gave `getFileLocation`.
   */
  addRecentFile?(req: HostRecentFile): Promise<{ ok: true } | HostFailure>;

  /**
   * K0110: whether this user may use the AIアシスタント here, and how it is shown. The host stands in for the AI service (ibisWorks: the administrator allows it or not, and the
   * address it calls is the host's own and fixed; the user chooses nothing and the browser holds no key). Without this and `aiStreamChat`, ibisOffice shows no AIアシスタント.
   */
  aiGetStatus?(): Promise<{ ok: true; enabled: boolean; label?: string; destination?: string; limits?: { maxChars?: number } } | HostFailure>;

  /**
   * K0110: ask the AI and give the answer as events, a piece at a time. `request` is the conversation (`system`, `messages`, `tools`); the host sends it to its AI and turns the answer into
   * these events. The returned promise ends when the answer has (it need not carry anything). `signal` is aborted when the user stops: the host closes its connection and gives no more events.
   * After a `done` or an `error` no event is given.
   */
  aiStreamChat?(request: HostAiRequest, onEvent: (event: HostAiEvent) => void, signal: AbortSignal): Promise<void>;

  /**
   * Open an external URL (the help's 'source code (AGPL)', a link in a document). The host opens a new tab.
   * The check of the scheme and `noopener,noreferrer` are the host's, in one place; ibisOffice does not open it itself.
   * A host without it: opening links is off.
   */
  openUrl?(req: { url: string }): Promise<{ ok: true } | HostFailure>;

  /**
   * Print. ibisOffice makes the PDF and hands it over; the host opens it in a new tab (the browser's PDF viewer prints it).
   * tab: the empty tab the bridge opened right after the click on print (so that the pop-up blocker does not stop it while the PDF is made).
   * The host shows the PDF there, or (tab null) opens a tab itself. A host without it: the bridge's default is used.
   */
  printPdf?(req: { name: string; bytes: ArrayBuffer; tab: WindowProxy | null }): Promise<{ ok: true } | HostFailure>;

  /**
   * Asked before a file leaves for the user's own computer (the download of the browser). Optional (K0130).
   * Called once for each save or export that would be downloaded: 保存 as a download from the file window (features.localFiles), a copy, an export (PDF, images, CSV, TSV, HTML, ...).
   * `name` is the name the file will have (with its extension, as the user typed it); `kind` is 'save' (保存, コピーを作成: the document itself) or 'export' (書き出し: another format of it).
   * `{ ok: true }`: the file is downloaded. A `HostFailure`, a rejection, a throw, a time-out or any other answer: nothing is written, and the user is shown the failure's `message`
   * (or a standard text when there is none).
   * Not called for: the download button (the `download` event, which the host already has), printing, and what goes to the host's storage (saveFile, saveFileAs).
   * A host without it (or no host): the file is downloaded as before.
   */
  beforeLocalSave?(req: { name: string; kind: 'save' | 'export' }): Promise<{ ok: true } | HostFailure>;
}

// ---------- Notices (ibisOffice -> host; no answer) ----------

export type IbisOfficeEvent =
  | { type: 'ready' } // started (load is accepted)
  | { type: 'loaded'; name: string; kind: string } // canonical kind id from ibisOffice (e.g. Kind::own_extension)
  | { type: 'dirty'; dirty: boolean; fileId?: string } // whether there are unsaved changes changed (fileId omitted: primary document, K0213 D10)
  | { type: 'documentChanged'; source: 'local' | 'host' | 'new' } // the document was replaced (opened from local, a new one)
  | { type: 'saved'; trigger: 'user' | 'auto' | 'close'; fileId?: string } // saved (the host's saveFile returned ok; fileId omitted: primary document, K0213 D10)
  | { type: 'documentAdded'; fileId: string; name: string; kind: string } // K0213 D10: a secondary document was created and added as a tab (canonical kind id, e.g. Kind::own_extension)
  | { type: 'documentClosed'; fileId: string } // K0213 D10: a secondary document tab was closed
  | { type: 'openFailed'; name: string; error: string } // a document could not be opened (the name it was given, the reason)
  | { type: 'rendered'; name: string; kind: string } // the document's first view is drawn (#418)
  | { type: 'loadProgress'; name: string; done: number; total: number; unit: 'sheet' } // `done` of the `total` parts of the document are read (#418)
  | { type: 'loadCompleted'; name: string } // all of the document is read (#418)
  | { type: 'closeRequested' } // the close button (the question about unsaved changes is done)
  | { type: 'download'; name: string; bytes: ArrayBuffer } // the download button (existing)
  | { type: 'error'; message: string }; // a failure to start or load

// ---------- Command bridge types (K0295, host -> ibisOffice) ----------

/** A tool of the catalog: the same name, description and JSON Schema as an MCP `tools/list` entry. */
export interface HostTool {
  name: string;
  description: string;
  inputSchema: Record<string, unknown>;
  /** true: the tool does not modify the document. */
  readOnly: boolean;
  /** true: the result carries the document's text (treat as data, not instructions). */
  returnsContent: boolean;
}

/** A category of tools returned by `listCommandCategories`. */
export interface HostToolCategory {
  id: string;
  title: string;
  description: string;
  count: number;
}

/** Structured error returned by `runCommand` and high-level editing calls so an AI agent can recover. */
export interface HostToolError {
  code: string;
  message: string;
  line?: number;
  /** On `timeout` / `aborted`: whether partial modifications may remain in the document. */
  partialChanges?: boolean;
}

/** The result of `runCommand` and high-level editing calls. */
export type HostToolResult =
  | { ok: true; value: unknown }
  | { ok: false; error: HostToolError };

/** The kinds of document of this protocol: the one list of them here. */
// ext-list-ok: the names of the protocol's kinds, not extensions of files (Rust checks them with `document_types`)
export type HostDocKind = 'docx' | 'xlsx' | 'pptx' | 'pdf';
/** The kinds a new document can be made of. */
export type HostNewDocKind = Exclude<HostDocKind, 'pdf'>;
export type HostCellValue = string | number | boolean | null;

// ---------- What ibisOffice offers (host -> ibisOffice) ----------

export interface IbisOfficeHandle {
  /** Open a document (replacing the current one). */
  load(doc: HostDocument): Promise<void>;
  /** Switch read-only on or off. message: the text of the information bar. */
  setReadOnly(readOnly: boolean, message?: string): void;
  /** A notice from the host to the user (the information bar). It replaces the previous one of the same level; null clears. */
  notify(notice: { level: 'info' | 'warn' | 'error'; message: string; id?: string } | null): void;
  /** The current contents (the same bytes as a save). For a host that wants to check before closing. */
  snapshot(): Promise<{ name: string; bytes: ArrayBuffer }>;
  /** Clean up (call before removing the iframe). */
  destroy(): void;
  /** List the catalog tool categories available in the browser version (with tool counts). */
  listCommandCategories(): Promise<HostToolCategory[]>;
  /** List the catalog tools available in the browser version (excluding local-path tools); pass a category id to filter. */
  listCommands(category?: string): Promise<HostTool[]>;
  /** Execute a catalog tool by name (default timeoutMs: 60000). */
  runCommand(name: string, args?: Record<string, unknown>, options?: { signal?: AbortSignal; timeoutMs?: number }): Promise<HostToolResult>;
  /** Create a new blank docx, xlsx or pptx document in the editor. */
  newDocument(kind: HostNewDocKind, name?: string): Promise<void>;
  /** Open a csv, tsv, xlsx, xlsm, docx, pptx or pdf file from raw bytes (UTF-8 / CP932 auto-detected for CSV/TSV). */
  openBytes(name: string, bytes: ArrayBuffer): Promise<void>;
  /** Write values or formulas (`=...`) to an A1 range on `sheet`. */
  setRange(sheet: string, ref: string, values: HostCellValue[][]): Promise<HostToolResult>;
  /** Read computed cell values (`format: 'value'`, default; dates as ISO) or formatted display text (`format: 'display'`) as TSV. */
  getRangeTsv(sheet: string, ref: string, options?: { format?: 'value' | 'display' }): Promise<string>;
  /** Read computed cell values (`format: 'value'`, default) or formatted display text (`format: 'display'`) as a JSON 2D array. */
  getRange(sheet: string, ref: string, options?: { format?: 'value' | 'display' }): Promise<HostCellValue[][]>;
  /** Insert a chart in the active xlsx, pptx or docx document. */
  insertChart(args: Record<string, unknown>): Promise<HostToolResult>;
  /** Append a slide to the active presentation (optionally setting layout, title and body). */
  addSlide(args?: { layout?: string; title?: string; body?: string }): Promise<HostToolResult>;
  /** Insert a PNG/JPEG picture with EXIF orientation applied; `slideIndex` is 1-based (default: current slide). */
  insertPicture(bytes: ArrayBuffer, args?: { fit?: 'slide' | 'page' | 'none'; slideIndex?: number }): Promise<HostToolResult>;
  /** Export the active document as docx, xlsx, pptx (macros stripped) or pdf. */
  exportBytes(kind: HostDocKind): Promise<{ name: string; bytes: ArrayBuffer }>;
}

/** What `aiStreamChat` is given (`tool` turns carry the result of a tool the AI called; `args` is JSON text). */
export interface HostAiRequest {
  system: string;
  messages: {
    role: 'user' | 'assistant' | 'tool';
    text: string;
    calls?: { id: string; name: string; args: string }[];
    callId?: string;
    toolName?: string;
  }[];
  tools?: { name: string; description: string; parameters: unknown }[];
}

/** An event of the answer. A tool call comes in pieces (the same `index` is the same call; `args` is a piece of the JSON text). */
export type HostAiEvent =
  | { type: 'text'; text: string }
  | { type: 'tool_call'; index: number; id?: string; name?: string; args?: string }
  | { type: 'done' }
  | { type: 'error'; code: 'disabled' | 'limit' | 'unauthorized' | 'unavailable' | 'other'; message: string };

export interface IbisOfficeMount {
  options?: IbisOfficeOptions;
  host?: IbisOfficeHost;
  onEvent?(event: IbisOfficeEvent): void;
}

/** The functions the bridge hands ibisOffice for printing (same origin form; the cross origin form uses the messages of the same names). */
export interface IbisOfficeBridgeFunctions {
  printBegin(): void;
  printCancel(): void;
}

/** What the loader inside the iframe publishes as `window.IbisOffice` (same origin form). */
export interface IbisOfficeLoader {
  protocol: number;
  /** Resolves when the loader accepts connect (it does not wait for the wasm download). */
  ready: Promise<void>;
  /** Accepts the host's functions once. */
  connect(init: IbisOfficeMount & { bridge?: IbisOfficeBridgeFunctions }): Promise<IbisOfficeHandle>;
  /** Direct embedding (the loader and the host in the same page). */
  mount?(container: HTMLElement, init: IbisOfficeMount): Promise<IbisOfficeHandle>;
}

declare global {
  interface Window {
    IbisOffice?: IbisOfficeLoader;
  }
}

/** Direct embedding: the loader (main.js) is in this very page. The editor fills the page; `container` is the element it is for. */
export function mount(container: HTMLElement, init: IbisOfficeMount): Promise<IbisOfficeHandle> {
  const loader = window.IbisOffice;
  if (!loader?.mount) {
    return Promise.reject(new Error('ibisOffice: the loader (main.js, with ?host=1) is not in this page'));
  }
  return loader.mount(container, init);
}

// ---------- The bridge: attachIframe ----------

/** The names of the functions of `IbisOfficeHost`. */
export const HOST_METHODS = ['listFolder', 'checkSaveTarget', 'openFile', 'readFile', 'saveFile', 'saveFileAs', 'renameFile', 'getFileLocation', 'lockFile', 'releaseFile', 'deleteFile', 'openUrl', 'printPdf', 'beforeLocalSave', 'listRecentFiles', 'addRecentFile', 'aiGetStatus', 'aiStreamChat'] as const;
export type HostMethod = (typeof HOST_METHODS)[number];

const PRINT_TAB_URL_LIFETIME_MS = 10 * 60 * 1000;

export type AttachIframeInit = IbisOfficeMount & {
  /**
   * The origin the iframe is served from. Absent, or the host's own: the same origin form (direct calls of functions).
   * Another origin: the postMessage form, used for targetOrigin and for checking what is received (e.g. 'https://ibisoffice.example.com').
   */
  officeOrigin?: string;
  /** Seconds to wait for the loader (same origin form) or for hello (cross origin form). Default 10. */
  connectTimeoutSeconds?: number;
};

function failure(message: string): HostFailure {
  return { ok: false, reason: 'other', message };
}

function describeError(error: unknown): string {
  if (error && typeof (error as { message?: unknown }).message === 'string') {
    return (error as { message: string }).message;
  }
  return String(error);
}

/** The print tab: opened empty right after the click, shown the PDF later, closed on cancel. */
class PrintTab {
  private tab: WindowProxy | null = null;
  private opened = false;

  begin(): void {
    this.cancel();
    // `window.open` with 'noopener' would return null; the tab's opener is cut after it is opened.
    const tab = window.open('', '_blank');
    if (tab) {
      try {
        tab.opener = null;
      } catch {
        // A browser that does not allow it: the tab is still empty and ours.
      }
    }
    this.tab = tab;
    this.opened = true;
  }

  /** The tab kept by `begin`, handed over (it is no longer ours to close). */
  take(): WindowProxy | null {
    const tab = this.tab;
    this.tab = null;
    this.opened = false;
    return tab;
  }

  cancel(): void {
    const tab = this.tab;
    this.tab = null;
    this.opened = false;
    if (tab && !tab.closed) {
      tab.close();
    }
  }

  get isOpen(): boolean {
    return this.opened;
  }
}

/** The host as ibisOffice sees it: the host's functions, with a default printPdf unless the host gave one or printing is off. */
function prepareHost(host: IbisOfficeHost | undefined, options: IbisOfficeOptions | undefined): { host: IbisOfficeHost; print: PrintTab } {
  const print = new PrintTab();
  // The host may be a class instance: its methods are on the prototype, which a spread would drop. Each name is read (own or inherited)
  // and bound to the host, so `this` works.
  const wrapped: IbisOfficeHost = {};
  if (host) {
    for (const name of HOST_METHODS) {
      const fn = (host as unknown as Record<string, unknown>)[name];
      if (typeof fn === 'function') {
        (wrapped as unknown as Record<string, unknown>)[name] = (fn as (...a: unknown[]) => unknown).bind(host);
      }
    }
  }
  if (options?.features?.print !== false) {
    const own = host?.printPdf?.bind(host);
    wrapped.printPdf = async (req) => {
      const tab = print.take();
      try {
        if (own) {
          return await own({ name: req.name, bytes: req.bytes, tab });
        }
        const url = URL.createObjectURL(new Blob([req.bytes], { type: 'application/pdf' }));
        setTimeout(() => URL.revokeObjectURL(url), PRINT_TAB_URL_LIFETIME_MS);
        if (tab && !tab.closed) {
          tab.location.href = url;
        } else {
          window.open(url, '_blank', 'noopener,noreferrer');
        }
        return { ok: true };
      } catch (error) {
        tab?.close();
        return failure(describeError(error));
      }
    };
  } else {
    delete wrapped.printPdf;
  }
  return { host: wrapped, print };
}

/** Why `attachIframe` could not connect. */
export type ConnectErrorReason =
  | 'originMismatch'   // the iframe is not of the origin the call says (it went to another page, or it is not the same-origin form)
  | 'loaderTimeout'    // the loader (index.html?host=1) did not publish window.IbisOffice, or did not become ready, in time
  | 'helloTimeout'     // another origin: no hello from the iframe in time
  | 'connectTimeout'   // another origin: the iframe did not answer connect in time
  | 'protocolMismatch' // the host and ibisOffice speak different versions of the interface
  | 'refused';         // ibisOffice refused the connection (its message is the error's message)

/** What `attachIframe` rejects with when it cannot connect: tell the cause by `reason`, not by the message. */
export class IbisOfficeConnectError extends Error {
  readonly reason: ConnectErrorReason;
  constructor(reason: ConnectErrorReason, message: string) {
    super(message);
    this.name = 'IbisOfficeConnectError';
    this.reason = reason;
  }
}

function timeoutPromise<T>(ms: number, error: Error): { promise: Promise<T>; cancel(): void } {
  let timer: ReturnType<typeof setTimeout> | undefined;
  const promise = new Promise<T>((_, reject) => {
    timer = setTimeout(() => reject(error), ms);
  });
  return { promise, cancel: () => timer !== undefined && clearTimeout(timer) };
}

/**
 * Connect an iframe that serves ibisOffice. Same origin as the host (or no officeOrigin): the host's functions are handed over as
 * they are and nothing is posted. Another origin: one MessageChannel port after hello / connect.
 */
export async function attachIframe(iframe: HTMLIFrameElement, init: AttachIframeInit): Promise<IbisOfficeHandle> {
  const timeoutMs = (init.connectTimeoutSeconds ?? 10) * 1000;
  const officeOrigin = init.officeOrigin;
  if (officeOrigin === undefined || officeOrigin === location.origin) {
    return attachSameOrigin(iframe, init, timeoutMs);
  }
  return attachCrossOrigin(iframe, init, officeOrigin, timeoutMs);
}

async function attachSameOrigin(iframe: HTMLIFrameElement, init: AttachIframeInit, timeoutMs: number): Promise<IbisOfficeHandle> {
  const deadline = Date.now() + timeoutMs;
  let loader: IbisOfficeLoader | undefined;
  // The loader publishes window.IbisOffice before it waits for anything, so it is looked for until it is there (the iframe's 'load'
  // may have fired before this call, or be later than the script).
  for (;;) {
    const win = iframe.contentWindow;
    if (win) {
      let sameOrigin = false;
      let blank = false;
      try {
        // Right after the iframe is made it shows about:blank (its origin reads "null"): the real page is not loaded yet, so wait for it.
        blank = win.location.href === 'about:blank';
        // Another origin throws when it is read: the iframe went to another page (or this is not the same origin form).
        sameOrigin = win.location.origin === location.origin;
      } catch {
        sameOrigin = false;
      }
      if (!blank) {
        if (!sameOrigin) {
          throw new IbisOfficeConnectError('originMismatch', 'ibisOffice: the iframe is not of the same origin as the host');
        }
        loader = (win as Window).IbisOffice;
        if (loader) {
          break;
        }
      }
    }
    if (Date.now() > deadline) {
      throw new IbisOfficeConnectError('loaderTimeout', 'ibisOffice: the loader did not start in time');
    }
    await new Promise((resolve) => setTimeout(resolve, 25));
  }
  if (loader.protocol !== IBISOFFICE_HOST_PROTOCOL) {
    throw new IbisOfficeConnectError('protocolMismatch', `ibisOffice: the protocol differs (host ${IBISOFFICE_HOST_PROTOCOL}, ibisOffice ${loader.protocol})`);
  }
  const wait = timeoutPromise<never>(Math.max(1, deadline - Date.now()), new IbisOfficeConnectError('loaderTimeout', 'ibisOffice: the loader did not become ready in time'));
  try {
    await Promise.race([loader.ready, wait.promise]);
  } finally {
    wait.cancel();
  }
  const { host, print } = prepareHost(init.host, init.options);
  const rawHandle = await loader.connect({
    options: init.options,
    host,
    onEvent: init.onEvent,
    bridge: { printBegin: () => print.begin(), printCancel: () => print.cancel() },
  });
  // An ArrayBuffer allocated inside the iframe's JS realm fails `buf instanceof ArrayBuffer` in the host's realm:
  // adopt returned buffers into the host realm so callers (and structured checks) see a host ArrayBuffer.
  const adoptBuffer = (buf: ArrayBuffer): ArrayBuffer => (buf instanceof ArrayBuffer ? buf : new Uint8Array(buf).slice().buffer);
  return {
    ...rawHandle,
    snapshot: async () => {
      const res = await rawHandle.snapshot();
      return { name: res.name, bytes: adoptBuffer(res.bytes) };
    },
    exportBytes: async (kind) => {
      const res = await rawHandle.exportBytes(kind);
      return { name: res.name, bytes: adoptBuffer(res.bytes) };
    },
  };
}

interface PortRequest {
  id: number;
  method: string;
  params?: Record<string, unknown>;
}

interface PortResponse {
  id: number;
  result?: unknown;
  error?: { message: string };
}

async function attachCrossOrigin(iframe: HTMLIFrameElement, init: AttachIframeInit, officeOrigin: string, timeoutMs: number): Promise<IbisOfficeHandle> {
  const { host, print } = prepareHost(init.host, init.options);
  const capabilities = HOST_METHODS.filter((name) => typeof host[name] === 'function');

  // 1. hello from the iframe (only its own window, from the origin it is served from).
  await new Promise<void>((resolve, reject) => {
    const timer = setTimeout(() => {
      window.removeEventListener('message', onHello);
      reject(new IbisOfficeConnectError('helloTimeout', 'ibisOffice: no hello from the iframe in time'));
    }, timeoutMs);
    function onHello(event: MessageEvent): void {
      const data = event.data as { source?: string; type?: string; protocol?: number } | null;
      if (event.origin !== officeOrigin || event.source !== iframe.contentWindow || !data || data.source !== 'ibisoffice' || data.type !== 'hello') {
        return;
      }
      clearTimeout(timer);
      window.removeEventListener('message', onHello);
      if (data.protocol !== IBISOFFICE_HOST_PROTOCOL) {
        reject(new IbisOfficeConnectError('protocolMismatch', `ibisOffice: the protocol differs (host ${IBISOFFICE_HOST_PROTOCOL}, ibisOffice ${String(data.protocol)})`));
      } else {
        resolve();
      }
    }
    window.addEventListener('message', onHello);
  });

  // 2. connect, with one end of a channel; from here on the port is the only way.
  const channel = new MessageChannel();
  const port = channel.port1;
  let nextId = 1;
  const pending = new Map<number, { resolve(value: unknown): void; reject(error: Error): void; timer: ReturnType<typeof setTimeout> }>();
  let destroyed = false;
  let onEvent = init.onEvent;
  /** The streams being answered (K0110: `aiStreamChat`), to be aborted by the iframe's `{ abort: id }`. */
  const streams = new Map<number, AbortController>();

  const ready = new Promise<void>((resolve, reject) => {
    const timer = setTimeout(() => reject(new IbisOfficeConnectError('connectTimeout', 'ibisOffice: the iframe did not answer connect in time')), timeoutMs);
    const first = (event: MessageEvent): void => {
      const data = event.data as { type?: string; message?: string } | null;
      if (data?.type === 'ready') {
        clearTimeout(timer);
        resolve();
      } else if (data?.type === 'error') {
        clearTimeout(timer);
        reject(new IbisOfficeConnectError('refused', data.message ?? 'ibisOffice: refused'));
      }
    };
    port.addEventListener('message', first);
    port.start();
    setTimeout(() => port.removeEventListener('message', first), timeoutMs + 1000);
  });
  iframe.contentWindow?.postMessage(
    { source: 'ibisoffice-host', type: 'connect', protocol: IBISOFFICE_HOST_PROTOCOL, options: init.options ?? {}, capabilities },
    officeOrigin,
    [channel.port2],
  );

  const answer = (id: number, body: { result?: unknown; error?: { message: string } }, transfer: Transferable[] = []): void => {
    if (!destroyed) {
      port.postMessage({ id, ...body }, transfer);
    }
  };

  port.addEventListener('message', (event: MessageEvent) => {
    const data = event.data as (Partial<PortRequest> & Partial<PortResponse> & { event?: IbisOfficeEvent }) | null;
    if (!data || typeof data !== 'object') {
      return;
    }
    if (typeof (data as { abort?: unknown }).abort === 'number') {
      streams.get((data as { abort: number }).abort)?.abort();
      return;
    }
    if (data.event) {
      try {
        onEvent?.(data.event);
      } catch (error) {
        console.error(error);
      }
      return;
    }
    if (typeof data.method === 'string' && typeof data.id === 'number') {
      // A request from ibisOffice to the host's function.
      const id = data.id;
      const method = data.method as HostMethod;
      if (method === 'printBegin' as string) {
        print.begin();
        answer(id, { result: { ok: true } });
        return;
      }
      if (method === 'printCancel' as string) {
        print.cancel();
        answer(id, { result: { ok: true } });
        return;
      }
      const fn = (HOST_METHODS as readonly string[]).includes(method) ? host[method] : undefined;
      if (typeof fn !== 'function') {
        answer(id, { error: { message: `no such function: ${String(data.method)}` } });
        return;
      }
      if ((data as { stream?: boolean }).stream === true && method === 'aiStreamChat') {
        // K0110: the events go back over the port as they come (`{ id, stream: event }`); the call ends with `{ id, result }`. An abort comes as `{ abort: id }`.
        const controller = new AbortController();
        streams.set(id, controller);
        const send = (event: unknown): void => {
          if (!destroyed && !controller.signal.aborted) {
            port.postMessage({ id, stream: event });
          }
        };
        Promise.resolve()
          .then(() => (fn as (request: unknown, onEvent: (e: unknown) => void, signal: AbortSignal) => Promise<void>).call(host, (data.params as { request?: unknown } | undefined)?.request ?? {}, send, controller.signal))
          .catch((error) => send({ type: 'error', code: 'unavailable', message: describeError(error) }))
          .then(() => {
            streams.delete(id);
            answer(id, { result: { ok: true } });
          });
        return;
      }
      Promise.resolve()
        .then(() => (fn as (req: unknown) => Promise<unknown>).call(host, data.params ?? {}))
        .then(
          (result) => answer(id, { result }),
          (error) => answer(id, { error: { message: describeError(error) } }),
        );
      return;
    }
    if (typeof data.id === 'number') {
      const entry = pending.get(data.id);
      if (entry) {
        pending.delete(data.id);
        clearTimeout(entry.timer);
        if (data.error) {
          entry.reject(new Error(data.error.message));
        } else {
          entry.resolve(data.result);
        }
      }
    }
  });

  await ready;

  const request = <T>(method: string, params: unknown, transfer: Transferable[] = [], ms = 120000): Promise<T> =>
    new Promise<T>((resolve, reject) => {
      if (destroyed) {
        reject(new Error('ibisOffice: destroyed'));
        return;
      }
      const id = nextId++;
      const timer = setTimeout(() => {
        pending.delete(id);
        reject(new Error(`ibisOffice: ${method} timed out`));
      }, ms);
      pending.set(id, { resolve: resolve as (value: unknown) => void, reject, timer });
      port.postMessage({ id, method, params }, transfer);
    });

  return {
    load: async (doc) => {
      await request<void>('load', doc, [doc.bytes], 600000);
    },
    setReadOnly: (readOnly, message) => void request('setReadOnly', { readOnly, message }).catch(console.error),
    notify: (notice) => void request('notify', { notice }).catch(console.error),
    snapshot: () => request('snapshot', {}, [], 600000),
    listCommandCategories: () => request<HostToolCategory[]>('listCommandCategories', {}, [], 60000),
    listCommands: (category) => request<HostTool[]>('listCommands', category === undefined ? {} : { category }, [], 60000),
    runCommand: (name, args, options) => {
      if (destroyed) {
        return Promise.reject(new Error('ibisOffice: destroyed'));
      }
      const timeoutMs = typeof options?.timeoutMs === 'number' && options.timeoutMs > 0 ? options.timeoutMs : 60000;
      const signal = options?.signal;
      if (signal?.aborted) {
        return Promise.resolve({ ok: false, error: { code: 'aborted', message: 'The command was aborted', partialChanges: false } });
      }
      return new Promise<HostToolResult>((resolve, reject) => {
        const id = nextId++;
        let settled = false;
        const finish = (result: HostToolResult): void => {
          if (settled) {
            return;
          }
          settled = true;
          pending.delete(id);
          clearTimeout(timer);
          signal?.removeEventListener('abort', onAbort);
          resolve(result);
        };
        const onAbort = (): void => {
          try {
            port.postMessage({ abortCommand: id });
          } catch {
            // Closed port.
          }
          finish({ ok: false, error: { code: 'aborted', message: 'The command was aborted', partialChanges: false } });
        };
        const timer = setTimeout(() => {
          try {
            port.postMessage({ abortCommand: id });
          } catch {
            // Closed port.
          }
          finish({ ok: false, error: { code: 'timeout', message: `The command timed out after ${timeoutMs} ms`, partialChanges: false } });
        }, timeoutMs);
        signal?.addEventListener('abort', onAbort, { once: true });
        pending.set(id, {
          resolve: (value) => {
            if (!settled) {
              settled = true;
              clearTimeout(timer);
              signal?.removeEventListener('abort', onAbort);
              resolve(value as HostToolResult);
            }
          },
          reject: (err) => {
            if (!settled) {
              settled = true;
              clearTimeout(timer);
              signal?.removeEventListener('abort', onAbort);
              reject(err);
            }
          },
          timer,
        });
        port.postMessage({ id, method: 'runCommand', params: { name, args: args ?? {}, timeoutMs } });
      });
    },
    newDocument: (kind, name) => request<void>('newDocument', { kind, name }, [], 120000),
    openBytes: (name, bytes) => request<void>('openBytes', { name, bytes }, [bytes], 600000),
    setRange: (sheet, ref, values) => request<HostToolResult>('setRange', { sheet, ref, values }, [], 120000),
    getRangeTsv: (sheet, ref, options) => request<string>('getRangeTsv', { sheet, ref, format: options?.format }, [], 120000),
    getRange: (sheet, ref, options) => request<HostCellValue[][]>('getRange', { sheet, ref, format: options?.format }, [], 120000),
    insertChart: (args) => request<HostToolResult>('insertChart', { args }, [], 120000),
    addSlide: (args) => request<HostToolResult>('addSlide', { args: args ?? {} }, [], 120000),
    insertPicture: (bytes, args) => request<HostToolResult>('insertPicture', { bytes, args: args ?? {} }, [bytes], 120000),
    exportBytes: (kind) => request<{ name: string; bytes: ArrayBuffer }>('exportBytes', { kind }, [], 600000),
    destroy: () => {
      if (destroyed) {
        return;
      }
      void request('destroy', {}, [], 5000).catch(() => undefined);
      destroyed = true;
      onEvent = undefined;
      print.cancel();
      for (const entry of pending.values()) {
        clearTimeout(entry.timer);
      }
      pending.clear();
      port.close();
    },
  };
}
