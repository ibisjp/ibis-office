// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and masanork (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/226)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
// Browser-side WebCrypto + IndexedDB key store and direct `fetch` `direct_post` for the spreadsheet
// Verifiable Credentials panel (K0072 D4-B, K11, W2-W4).
//
// Every private key is stored in IndexedDB (`ibisoffice-verifiable-credentials`) as a non-extractable
// WebCrypto `CryptoKey` (`extractable: false`), so neither JavaScript nor WebAssembly can read the
// private scalar `d`. OpenID4VP `direct_post` goes directly from the browser via `fetch` with
// `redirect: 'manual'` (no relay server, no redirects followed).

export type VcKeyRole = 'issuer' | 'holder';

export interface VcPublicKeyInfo {
  thumbprint: string;
  publicJwk: string;
}

export interface VcStoredKey {
  privateKey: CryptoKey;
  publicJwk: string;
  thumbprint: string;
}

export interface VcKeyStoreBackend {
  get(role: VcKeyRole): Promise<VcStoredKey | null>;
  put(role: VcKeyRole, record: VcStoredKey): Promise<void>;
  delete(role: VcKeyRole): Promise<void>;
}

export type VcDirectPostResult =
  | { status: number; body: string }
  | { failure: 'unreachable' | 'timeout' | 'tls' | 'network' };

export const VC_IDB_NAME = 'ibisoffice-verifiable-credentials';
export const VC_IDB_STORE = 'keys';

function openVcDb(): Promise<IDBDatabase> {
  return new Promise((resolve, reject) => {
    const open = indexedDB.open(VC_IDB_NAME, 1);
    open.onupgradeneeded = () => {
      if (!open.result.objectStoreNames.contains(VC_IDB_STORE)) {
        open.result.createObjectStore(VC_IDB_STORE);
      }
    };
    open.onerror = () => reject(open.error);
    open.onsuccess = () => resolve(open.result);
  });
}

export function indexedDbKeyStore(): VcKeyStoreBackend {
  return {
    async get(role: VcKeyRole): Promise<VcStoredKey | null> {
      const db = await openVcDb();
      return new Promise((resolve, reject) => {
        const tx = db.transaction(VC_IDB_STORE, 'readonly');
        const req = tx.objectStore(VC_IDB_STORE).get(role);
        req.onsuccess = () => resolve((req.result as VcStoredKey | undefined) ?? null);
        req.onerror = () => reject(req.error);
      });
    },
    async put(role: VcKeyRole, record: VcStoredKey): Promise<void> {
      const db = await openVcDb();
      return new Promise((resolve, reject) => {
        const tx = db.transaction(VC_IDB_STORE, 'readwrite');
        tx.objectStore(VC_IDB_STORE).put(record, role);
        tx.oncomplete = () => resolve();
        tx.onerror = () => reject(tx.error);
        tx.onabort = () => reject(tx.error);
      });
    },
    async delete(role: VcKeyRole): Promise<void> {
      const db = await openVcDb();
      return new Promise((resolve, reject) => {
        const tx = db.transaction(VC_IDB_STORE, 'readwrite');
        tx.objectStore(VC_IDB_STORE).delete(role);
        tx.oncomplete = () => resolve();
        tx.onerror = () => reject(tx.error);
        tx.onabort = () => reject(tx.error);
      });
    },
  };
}

function base64urlEncode(bytes: Uint8Array): string {
  let binary = '';
  for (let i = 0; i < bytes.length; i += 1) {
    binary += String.fromCharCode(bytes[i]);
  }
  return btoa(binary).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/g, '');
}

/** Canonical RFC 7638 public JWK JSON string (`{"crv":"P-256","kty":"EC","x":"...","y":"..."}`). */
function canonicalPublicJwk(x: string, y: string): string {
  return JSON.stringify({ crv: 'P-256', kty: 'EC', x, y });
}

/** First 12 Base64url characters of the RFC 7638 SHA-256 JWK thumbprint (matches `Es256KeyPair::thumbprint_short`). */
async function thumbprintShort(subtle: SubtleCrypto, publicJwk: string): Promise<string> {
  const digest = await subtle.digest('SHA-256', new TextEncoder().encode(publicJwk));
  return base64urlEncode(new Uint8Array(digest)).slice(0, 12);
}

function assertRole(role: string): VcKeyRole {
  if (role === 'issuer' || role === 'holder') {
    return role;
  }
  throw new Error('invalid key role');
}

export interface VcBrowserRuntime {
  createKey(role: string): Promise<VcPublicKeyInfo>;
  importKey(role: string, jwkJson: string): Promise<VcPublicKeyInfo>;
  getKeyInfo(role: string): Promise<VcPublicKeyInfo | null>;
  deleteKey(role: string): Promise<void>;
  signEs256(role: string, message: Uint8Array): Promise<Uint8Array>;
  directPost(uri: string, body: string, timeoutMs: number): Promise<VcDirectPostResult>;
}

export function createVcRuntime(deps?: {
  subtle?: SubtleCrypto;
  store?: VcKeyStoreBackend;
  fetchFn?: typeof fetch;
}): VcBrowserRuntime {
  const getSubtle = (): SubtleCrypto => {
    const subtle = deps?.subtle ?? globalThis.crypto?.subtle;
    if (!subtle) {
      throw new Error('unavailable');
    }
    return subtle;
  };
  const store = deps?.store ?? indexedDbKeyStore();
  const fetchFn = deps?.fetchFn ?? ((input: RequestInfo | URL, init?: RequestInit) => globalThis.fetch(input, init));

  return {
    async createKey(roleRaw: string): Promise<VcPublicKeyInfo> {
      const role = assertRole(roleRaw);
      const subtle = getSubtle();
      // K0072 K11: private key is non-extractable (`extractable: false`).
      const pair = (await subtle.generateKey(
        { name: 'ECDSA', namedCurve: 'P-256' },
        false,
        ['sign', 'verify'],
      )) as CryptoKeyPair;
      const exported = await subtle.exportKey('jwk', pair.publicKey);
      if (exported.kty !== 'EC' || exported.crv !== 'P-256' || typeof exported.x !== 'string' || typeof exported.y !== 'string') {
        throw new Error('unavailable');
      }
      const publicJwk = canonicalPublicJwk(exported.x, exported.y);
      const thumbprint = await thumbprintShort(subtle, publicJwk);
      await store.put(role, { privateKey: pair.privateKey, publicJwk, thumbprint });
      return { thumbprint, publicJwk };
    },

    async importKey(roleRaw: string, jwkJson: string): Promise<VcPublicKeyInfo> {
      const role = assertRole(roleRaw);
      const subtle = getSubtle();
      let parsed: unknown;
      try {
        parsed = JSON.parse(jwkJson);
      } catch {
        throw new Error('not-a-private-key');
      }
      if (!parsed || typeof parsed !== 'object') {
        throw new Error('not-a-private-key');
      }
      const obj = parsed as Record<string, unknown>;
      if (obj.kty !== 'EC' || obj.crv !== 'P-256' || typeof obj.d !== 'string' || typeof obj.x !== 'string' || typeof obj.y !== 'string') {
        throw new Error('not-a-private-key');
      }
      let privateKey: CryptoKey;
      let publicKey: CryptoKey;
      try {
        privateKey = await subtle.importKey(
          'jwk',
          { kty: 'EC', crv: 'P-256', d: obj.d, x: obj.x, y: obj.y },
          { name: 'ECDSA', namedCurve: 'P-256' },
          false, // K0072 K11: never extractable once imported.
          ['sign'],
        );
        publicKey = await subtle.importKey(
          'jwk',
          { kty: 'EC', crv: 'P-256', x: obj.x, y: obj.y },
          { name: 'ECDSA', namedCurve: 'P-256' },
          true,
          ['verify'],
        );
        // Verify that (x, y) actually matches the private scalar `d` (K0072 K9).
        const probe = new Uint8Array([0x69, 0x62, 0x69, 0x73]);
        const sig = await subtle.sign({ name: 'ECDSA', hash: 'SHA-256' }, privateKey, probe);
        const ok = await subtle.verify({ name: 'ECDSA', hash: 'SHA-256' }, publicKey, sig, probe);
        if (!ok) {
          throw new Error('not-a-private-key');
        }
      } catch {
        throw new Error('not-a-private-key');
      }
      const publicJwk = canonicalPublicJwk(obj.x, obj.y);
      const thumbprint = await thumbprintShort(subtle, publicJwk);
      await store.put(role, { privateKey, publicJwk, thumbprint });
      return { thumbprint, publicJwk };
    },

    async getKeyInfo(roleRaw: string): Promise<VcPublicKeyInfo | null> {
      const role = assertRole(roleRaw);
      const rec = await store.get(role);
      if (!rec) {
        return null;
      }
      return { thumbprint: rec.thumbprint, publicJwk: rec.publicJwk };
    },

    async deleteKey(roleRaw: string): Promise<void> {
      const role = assertRole(roleRaw);
      await store.delete(role);
    },

    async signEs256(roleRaw: string, message: Uint8Array): Promise<Uint8Array> {
      const role = assertRole(roleRaw);
      const subtle = getSubtle();
      const rec = await store.get(role);
      if (!rec) {
        throw new Error('no-key');
      }
      // Copy out of wasm linear memory view before handing to WebCrypto.
      const copy = new Uint8Array(message.byteLength);
      copy.set(message);
      const sig = await subtle.sign({ name: 'ECDSA', hash: 'SHA-256' }, rec.privateKey, copy);
      const bytes = new Uint8Array(sig);
      if (bytes.byteLength !== 64) {
        throw new Error('bad-signature');
      }
      return bytes;
    },

    async directPost(uri: string, body: string, timeoutMs: number): Promise<VcDirectPostResult> {
      const controller = new AbortController();
      const timer = setTimeout(() => controller.abort(), Math.max(1000, timeoutMs));
      try {
        // K0072 W3 / P7: send directly to the verifier URI with `redirect: 'manual'` (never follow redirects, never via a relay).
        const response = await fetchFn(uri, {
          method: 'POST',
          headers: { 'Content-Type': 'application/x-www-form-urlencoded' },
          body,
          redirect: 'manual',
          signal: controller.signal,
        });
        if (response.type === 'opaqueredirect') {
          return { status: 302, body: '' };
        }
        const text = await response.text().catch(() => '');
        return { status: response.status, body: text };
      } catch (err) {
        if (err instanceof Error && err.name === 'AbortError') {
          return { failure: 'timeout' };
        }
        return { failure: 'network' };
      } finally {
        clearTimeout(timer);
      }
    },
  };
}
