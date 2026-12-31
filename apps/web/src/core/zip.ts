/**
 * Writes a ZIP archive with nothing in it but the files as they are. Audio hardly gets smaller by packing,
 * and this way the archive is a few headers between blobs, which the browser may keep outside its memory.
 *
 * The plain format counts in 32 bits. Whatever is larger needs an extension that not everything can open,
 * so `LARGEST_ZIP` is the end.
 */
import { encode, type Bytes } from './wasm';

export interface ZipFile {
  name: string;
  data: Blob;
  /** Of `data`, from `crc32`. */
  crc: number;
}

/** All bits set would mean that the real number is in that extension. */
export const LARGEST_ZIP = 0xffff_fffe;

const LOCAL = 30;
const CENTRAL = 46;
const END = 22;
/** 2.0, the oldest that knows folders. */
const VERSION = 20;
/** Names are UTF-8. */
const FLAGS = 0x0800;

/** Size of an archive of files with these names that are `size` bytes long each. */
export function zipSize(names: readonly string[], size: number): number {
  return names.reduce((sum, name) => sum + LOCAL + CENTRAL + 2 * encode(name).length + size, END);
}

export function zip(files: readonly ZipFile[], changed = new Date()): Blob {
  const parts: BlobPart[] = [];
  const directory: Bytes[] = [];
  let at = 0;
  for (const { name, data, crc } of files) {
    const letters = encode(name);
    // What both headers have in common, from the version on.
    const facts = (view: DataView, from: number) => {
      view.setUint16(from, VERSION, true);
      view.setUint16(from + 2, FLAGS, true);
      // `from + 4` is the way it is packed: not at all.
      view.setUint32(from + 6, dosTime(changed), true);
      view.setUint32(from + 10, crc, true);
      view.setUint32(from + 14, data.size, true);
      view.setUint32(from + 18, data.size, true);
      view.setUint16(from + 22, letters.length, true);
    };
    const local = header(LOCAL, 0x0403_4b50, letters);
    facts(local.view, 4);
    const central = header(CENTRAL, 0x0201_4b50, letters);
    central.view.setUint16(4, VERSION, true);
    facts(central.view, 6);
    central.view.setUint32(42, at, true);
    parts.push(local.bytes, data);
    directory.push(central.bytes);
    at += local.bytes.length + data.size;
  }
  const length = directory.reduce((sum, entry) => sum + entry.length, 0);
  if (at + length + END > LARGEST_ZIP) throw new RangeError('too large for a ZIP file');
  const end = header(END, 0x0605_4b50);
  end.view.setUint16(8, files.length, true);
  end.view.setUint16(10, files.length, true);
  end.view.setUint32(12, length, true);
  end.view.setUint32(16, at, true);
  return new Blob([...parts, ...directory, end.bytes], { type: 'application/zip' });
}

function header(size: number, signature: number, name: Bytes = new Uint8Array(0)): { bytes: Bytes; view: DataView } {
  const bytes = new Uint8Array(size + name.length);
  bytes.set(name, size);
  const view = new DataView(bytes.buffer);
  view.setUint32(0, signature, true);
  return { bytes, view };
}

/** Two seconds are its smallest step, and it begins in 1980. The time goes first, the date after it. */
function dosTime(when: Date): number {
  const year = Math.min(Math.max(when.getFullYear() - 1980, 0), 127);
  const date = (year << 9) | ((when.getMonth() + 1) << 5) | when.getDate();
  const time = (when.getHours() << 11) | (when.getMinutes() << 5) | (when.getSeconds() >> 1);
  return ((date << 16) | time) >>> 0;
}

let table: Uint32Array | undefined;

/** The checksum that ZIP uses. */
export function crc32(bytes: Uint8Array): number {
  table ??= Uint32Array.from({ length: 256 }, (_, n) => {
    for (let bit = 0; bit < 8; bit++) n = n & 1 ? 0xedb8_8320 ^ (n >>> 1) : n >>> 1;
    return n;
  });
  let crc = ~0;
  for (let i = 0; i < bytes.length; i++) crc = table[(crc ^ bytes[i]!) & 255]! ^ (crc >>> 8);
  return ~crc >>> 0;
}
