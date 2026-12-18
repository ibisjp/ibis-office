// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and masanork (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/226)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
import test from 'node:test';
import assert from 'node:assert/strict';
import { createVcRuntime, VC_IDB_NAME, type VcKeyRole, type VcKeyStoreBackend, type VcStoredKey } from '../verifiable-credentials.js';

function memoryStore(): VcKeyStoreBackend & { raw: Map<VcKeyRole, VcStoredKey> } {
  const raw = new Map<VcKeyRole, VcStoredKey>();
  return {
    raw,
    async get(role) {
      return raw.get(role) ?? null;
    },
    async put(role, rec) {
      raw.set(role, rec);
    },
    async delete(role) {
      raw.delete(role);
    },
  };
}

test('K0072 K11 & W4: WebCrypto key is non-extractable, persists in store, signs ES256, and deletes cleanly', async () => {
  assert.ok(!VC_IDB_NAME.toLowerCase().includes(['sor', 'ane'].join('')), 'IDB name has no fork product name');
  const store = memoryStore();
  const vc = createVcRuntime({ store });

  const created = await vc.createKey('holder');
  assert.equal(created.thumbprint.length, 12);
  const pub = JSON.parse(created.publicJwk) as Record<string, unknown>;
  assert.equal(pub.kty, 'EC');
  assert.equal(pub.crv, 'P-256');
  assert.equal(typeof pub.x, 'string');
  assert.equal(typeof pub.y, 'string');
  assert.equal('d' in pub, false, 'publicJwk must never carry private scalar d');

  // K11: stored CryptoKey is extractable === false and exportKey fails.
  const stored = store.raw.get('holder');
  if (!stored) {
    throw new Error('key stored');
  }
  assert.equal(stored.privateKey.extractable, false, 'private key must be non-extractable');
  await assert.rejects(globalThis.crypto.subtle.exportKey('jwk', stored.privateKey));

  // Sign and verify with the exported public key.
  const msg = new TextEncoder().encode('k0072-webcrypto-test');
  const sig = await vc.signEs256('holder', msg);
  assert.equal(sig.byteLength, 64);
  const pubCrypto = await globalThis.crypto.subtle.importKey('jwk', pub as JsonWebKey, { name: 'ECDSA', namedCurve: 'P-256' }, true, ['verify']);
  const sigCopy = new Uint8Array(sig.byteLength);
  sigCopy.set(sig);
  const valid = await globalThis.crypto.subtle.verify({ name: 'ECDSA', hash: 'SHA-256' }, pubCrypto, sigCopy, msg);
  assert.equal(valid, true);

  // Info returns public info only; delete removes it.
  const info = await vc.getKeyInfo('holder');
  assert.deepEqual(info, created);
  await vc.deleteKey('holder');
  assert.equal(await vc.getKeyInfo('holder'), null);
});

test('K0072 K9 & K11: importKey rejects public-only or mismatched JWK and imports valid private JWK as non-extractable', async () => {
  const store = memoryStore();
  const vc = createVcRuntime({ store });

  const extractablePair = (await globalThis.crypto.subtle.generateKey({ name: 'ECDSA', namedCurve: 'P-256' }, true, ['sign', 'verify'])) as CryptoKeyPair;
  const fullJwk = await globalThis.crypto.subtle.exportKey('jwk', extractablePair.privateKey);
  const pubOnly = { kty: 'EC', crv: 'P-256', x: fullJwk.x, y: fullJwk.y };
  await assert.rejects(vc.importKey('issuer', JSON.stringify(pubOnly)));

  const otherPair = (await globalThis.crypto.subtle.generateKey({ name: 'ECDSA', namedCurve: 'P-256' }, true, ['sign', 'verify'])) as CryptoKeyPair;
  const otherPub = await globalThis.crypto.subtle.exportKey('jwk', otherPair.publicKey);
  const mismatched = { kty: 'EC', crv: 'P-256', d: fullJwk.d, x: otherPub.x, y: otherPub.y };
  await assert.rejects(vc.importKey('issuer', JSON.stringify(mismatched)));

  const imported = await vc.importKey('issuer', JSON.stringify(fullJwk));
  assert.equal(imported.thumbprint.length, 12);
  assert.equal(store.raw.get('issuer')?.privateKey.extractable, false);
  assert.equal(imported.publicJwk.includes('"d"'), false);
});

test('K0072 W3 & P7: directPost sends directly via fetch with redirect:manual and treats opaque redirect as error', async () => {
  const calls: Array<{ url: string; init?: RequestInit }> = [];
  const vc = createVcRuntime({
    store: memoryStore(),
    fetchFn: async (input, init) => {
      calls.push({ url: String(input), init });
      if (String(input).endsWith('/redir')) {
        return { type: 'opaqueredirect', status: 0, text: async () => '' } as unknown as Response;
      }
      return new Response(JSON.stringify({ redirect_uri: 'https://verifier.example.org/done' }), { status: 200 });
    },
  });

  const ok = await vc.directPost('https://verifier.example.org/post', 'vp_token=abc&state=s1', 5000);
  assert.deepEqual(ok, { status: 200, body: '{"redirect_uri":"https://verifier.example.org/done"}' });
  assert.equal(calls.length, 1);
  assert.equal(calls[0].url, 'https://verifier.example.org/post');
  assert.equal(calls[0].init?.method, 'POST');
  assert.equal(calls[0].init?.redirect, 'manual');

  const redir = await vc.directPost('https://verifier.example.org/redir', 'vp_token=abc', 5000);
  assert.deepEqual(redir, { status: 302, body: '' });
});
