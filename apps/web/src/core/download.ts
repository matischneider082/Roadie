/** Hand the user a file through the browser's downloads. */
export function download(name: string, data: BlobPart, type: string): void {
  const url = URL.createObjectURL(new Blob([data], { type }));
  const link = document.createElement('a');
  link.href = url;
  link.download = name;
  link.click();
  // The browser reads the data after this returns.
  setTimeout(() => URL.revokeObjectURL(url), 60_000);
}

/** A song name as a file name Windows accepts. */
export function fileName(song: string, extension: string): string {
  const safe = song
    .replace(/[<>:"/\\|?*\u0000-\u001f]/g, ' ')
    .replace(/\s+/g, ' ')
    .replace(/^[. ]+|[. ]+$/g, '')
    .slice(0, 80);
  return `${safe || 'Untitled'}.${extension}`;
}
