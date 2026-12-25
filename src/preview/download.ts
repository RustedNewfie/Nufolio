/**
 * Shared browser download trigger for generated EPUB and source archive blobs.
 */
export function triggerBlobDownload(blob: Blob, fileName: string, revokeDelayMs = 1500): void {
  const url = URL.createObjectURL(blob);
  const a = document.createElement('a');
  a.href = url;
  a.download = fileName;
  document.body.appendChild(a);
  a.click();
  a.remove();
  window.setTimeout(() => URL.revokeObjectURL(url), revokeDelayMs);
}
