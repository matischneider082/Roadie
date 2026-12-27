/**
 * Zero-dependency WebCrypto encrypted API-key vault for standalone browser sessions.
 *
 * Derives a 256-bit AES-GCM key from the player's passphrase with PBKDF2-SHA256 (310,000 iterations,
 * random 16-byte salt) and encrypts a JSON map of provider keys with a random 12-byte IV.
 * Never persists plaintext API keys; uses `sessionStorage` on shared hosts and `localStorage` locally.
 */
import { isSharedAddress, type Shelf } from './keys';
import type { KeyProviderId } from './signin';

// ---------------------------------------------------------------- constants & types

/** Storage key for the encrypted `roadie-vault-v1` envelope. */
export const VAULT_STORAGE_KEY = 'roadie-vault-v1'; // gitleaks:allow
/** PBKDF2 iteration count matching OWASP SHA-256 guidance. */
export const VAULT_ITERATIONS = 310_000;
/** Minimum passphrase length accepted when creating or updating a vault. */
export const MIN_PASSPHRASE_LENGTH = 8;

/** Provider keys that may be stored inside the encrypted browser vault. */
export type VaultSecrets = Partial<Record<KeyProviderId, string>>;

/** Serialised ciphertext envelope written to Web Storage (zero plaintext key bytes). */
export interface VaultEnvelope {
  version: 1;
  kdf: 'PBKDF2-SHA256';
  iterations: number;
  salt: string;
  iv: string;
  ciphertext: string;
}

// ---------------------------------------------------------------- WebCrypto helpers

/** Encode raw bytes as unpadded base64url for compact JSON envelopes. */
function toBase64Url(bytes: Uint8Array): string {
  let binary = '';
  for (const byte of bytes) binary += String.fromCharCode(byte);
  return btoa(binary).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
}

/** Decode unpadded base64url back into a fresh `Uint8Array` backed by an `ArrayBuffer`. */
function fromBase64Url(encoded: string): Uint8Array<ArrayBuffer> {
  const padded = encoded.replace(/-/g, '+').replace(/_/g, '/') + '==='.slice((encoded.length + 3) % 4);
  const binary = atob(padded);
  const buffer = new ArrayBuffer(binary.length);
  const bytes = new Uint8Array(buffer);
  for (let i = 0; i < binary.length; i += 1) bytes[i] = binary.charCodeAt(i);
  return bytes;
}

/** Derive an AES-256-GCM key from a passphrase and salt via PBKDF2-SHA256. */
async function deriveKey(passphrase: string, salt: Uint8Array<ArrayBuffer>, iterations: number): Promise<CryptoKey> {
  const material = await crypto.subtle.importKey('raw', new TextEncoder().encode(passphrase), 'PBKDF2', false, [
    'deriveKey',
  ]);
  return crypto.subtle.deriveKey(
    { name: 'PBKDF2', salt, iterations, hash: 'SHA-256' },
    material,
    { name: 'AES-GCM', length: 256 },
    false,
    ['encrypt', 'decrypt'],
  );
}

/** Encrypt a provider-key map into a self-contained `VaultEnvelope`. */
export async function encryptVault(secrets: VaultSecrets, passphrase: string): Promise<VaultEnvelope> {
  if (passphrase.length < MIN_PASSPHRASE_LENGTH) {
    throw new Error(`Use a passphrase of at least ${MIN_PASSPHRASE_LENGTH} characters.`);
  }
  const salt = new Uint8Array(new ArrayBuffer(16));
  const iv = new Uint8Array(new ArrayBuffer(12));
  crypto.getRandomValues(salt);
  crypto.getRandomValues(iv);
  const key = await deriveKey(passphrase, salt, VAULT_ITERATIONS);
  const payload = new TextEncoder().encode(JSON.stringify(secrets));
  const sealed = await crypto.subtle.encrypt({ name: 'AES-GCM', iv }, key, payload);
  return {
    version: 1,
    kdf: 'PBKDF2-SHA256',
    iterations: VAULT_ITERATIONS,
    salt: toBase64Url(salt),
    iv: toBase64Url(iv),
    ciphertext: toBase64Url(new Uint8Array(sealed)),
  };
}

/** Decrypt and validate a `VaultEnvelope`, rejecting wrong passphrases or tampered bytes. */
export async function decryptVault(envelope: VaultEnvelope, passphrase: string): Promise<VaultSecrets> {
  if (
    !envelope ||
    envelope.version !== 1 ||
    envelope.kdf !== 'PBKDF2-SHA256' ||
    typeof envelope.iterations !== 'number' ||
    envelope.iterations < 100_000 ||
    typeof envelope.salt !== 'string' ||
    typeof envelope.iv !== 'string' ||
    typeof envelope.ciphertext !== 'string'
  ) {
    throw new Error('Encrypted vault data is malformed.');
  }
  try {
    const salt = fromBase64Url(envelope.salt);
    const iv = fromBase64Url(envelope.iv);
    const ciphertext = fromBase64Url(envelope.ciphertext);
    const key = await deriveKey(passphrase, salt, envelope.iterations);
    const opened = await crypto.subtle.decrypt({ name: 'AES-GCM', iv }, key, ciphertext);
    const parsed = JSON.parse(new TextDecoder().decode(opened)) as unknown;
    if (!parsed || typeof parsed !== 'object' || Array.isArray(parsed)) {
      throw new Error('Invalid payload');
    }
    const clean: VaultSecrets = {};
    for (const id of ['claude', 'openAi', 'gemini', 'openRouter'] as const) {
      const value = (parsed as Record<string, unknown>)[id];
      if (typeof value === 'string' && value.trim()) clean[id] = value.trim();
    }
    return clean;
  } catch {
    throw new Error('Wrong passphrase or corrupted vault data.');
  }
}

// ---------------------------------------------------------------- storage-backed vault wrapper

/** In-memory unlocked cache paired with encrypted persistence in browser storage. */
export class BrowserVault {
  readonly #shelf: Shelf | null;
  #unlocked: VaultSecrets | null = null;

  constructor(shelf: Shelf | null = defaultVaultShelf()) {
    this.#shelf = shelf;
  }

  /** Whether an encrypted vault envelope is currently saved in storage. */
  get hasSaved(): boolean {
    return this.#readEnvelope() !== null;
  }

  /** Whether the vault is unlocked in memory right now. */
  get unlocked(): boolean {
    return this.#unlocked !== null;
  }

  /** List provider ids currently present in the unlocked cache (never returns key bytes). */
  storedProviders(): KeyProviderId[] {
    if (!this.#unlocked) return [];
    return (['claude', 'openAi', 'gemini', 'openRouter'] as const).filter((id) => Boolean(this.#unlocked?.[id]));
  }

  /** Retrieve one decrypted key while unlocked, or null when locked or absent. */
  get(provider: KeyProviderId): string | null {
    return this.#unlocked?.[provider] ?? null;
  }

  /** Encrypt and store updated secrets (merges with unlocked entries when present). */
  async save(updates: VaultSecrets, passphrase: string): Promise<KeyProviderId[]> {
    const merged: VaultSecrets = { ...(this.#unlocked ?? {}) };
    for (const id of ['claude', 'openAi', 'gemini', 'openRouter'] as const) {
      const value = updates[id];
      if (value === undefined) continue;
      const trimmed = value.trim();
      if (trimmed) merged[id] = trimmed;
      else delete merged[id];
    }
    const envelope = await encryptVault(merged, passphrase);
    if (!this.#shelf) throw new Error('Browser storage is unavailable for saving the vault.');
    this.#shelf.setItem(VAULT_STORAGE_KEY, JSON.stringify(envelope));
    this.#unlocked = merged;
    return this.storedProviders();
  }

  /** Unlock the saved vault envelope into memory using the player's passphrase. */
  async unlock(passphrase: string): Promise<KeyProviderId[]> {
    const envelope = this.#readEnvelope();
    if (!envelope) throw new Error('No encrypted vault is saved in this browser yet.');
    this.#unlocked = await decryptVault(envelope, passphrase);
    return this.storedProviders();
  }

  /** Drop decrypted keys from memory while keeping the encrypted envelope on disk. */
  lock(): void {
    this.#unlocked = null;
  }

  /** Remove both the encrypted envelope and any unlocked keys in memory. */
  forget(): void {
    this.#unlocked = null;
    try {
      this.#shelf?.removeItem(VAULT_STORAGE_KEY);
    } catch {
      // Storage disabled; nothing remained persisted.
    }
  }

  /** Parse the stored JSON envelope safely without throwing on corrupted data. */
  #readEnvelope(): VaultEnvelope | null {
    try {
      const raw = this.#shelf?.getItem(VAULT_STORAGE_KEY);
      if (!raw) return null;
      return JSON.parse(raw) as VaultEnvelope;
    } catch {
      return null;
    }
  }
}

/** Keep vault ciphertext in `localStorage` locally and `sessionStorage` on shared origins. */
function defaultVaultShelf(): Shelf | null {
  try {
    return isSharedAddress() ? globalThis.sessionStorage ?? null : globalThis.localStorage ?? null;
  } catch {
    return null;
  }
}
