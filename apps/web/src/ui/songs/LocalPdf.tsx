import { useEffect, useRef, useState } from 'react';
import { AnnotationMode, getDocument, GlobalWorkerOptions, type PDFDocumentProxy } from 'pdfjs-dist';
import workerUrl from 'pdfjs-dist/build/pdf.worker.min.mjs?url';
import { Button } from '../controls';

GlobalWorkerOptions.workerSrc = workerUrl;

/** Render just the page pixels. No link, form, attachment, JavaScript or annotation layer is mounted. */
export function LocalPdf({ file }: { file: File }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const [doc, setDoc] = useState<PDFDocumentProxy | null>(null);
  const [page, setPage] = useState(1);
  const [zoom, setZoom] = useState(1);
  const [problem, setProblem] = useState('');
  useEffect(() => {
    let alive = true;
    let task: ReturnType<typeof getDocument> | undefined;
    setDoc(null); setPage(1); setProblem('');
    void file.arrayBuffer().then((data) => {
      if (!alive) return;
      task = getDocument({ data, enableXfa: false, useWasm: false, disableFontFace: true,
        useSystemFonts: false, maxImageSize: 16_000_000, canvasMaxAreaInBytes: 64_000_000, stopAtErrors: true });
      return task.promise.then((pdf) => { if (alive) {
        if (pdf.numPages > 500) throw new Error('PDF has more than 500 pages.');
        setDoc(pdf);
      } });
    }).catch(() => { if (alive) setProblem('This PDF could not be opened. It may be locked, damaged or too large.'); });
    return () => { alive = false; void task?.destroy().catch(() => {}); };
  }, [file]);
  useEffect(() => {
    if (!doc) return;
    let alive = true;
    let render: ReturnType<Awaited<ReturnType<PDFDocumentProxy['getPage']>>['render']> | undefined;
    setProblem('');
    void doc.getPage(page).then((pdfPage) => {
      if (!alive || !canvas.current) return;
      const raw = pdfPage.getViewport({ scale: 1 });
      if (!(raw.width > 0 && raw.height > 0)) throw new Error('Invalid page size.');
      const scale = Math.min(zoom * 1.5, 2400 / Math.max(raw.width, raw.height));
      const viewport = pdfPage.getViewport({ scale });
      const surface = canvas.current;
      surface.width = Math.ceil(viewport.width); surface.height = Math.ceil(viewport.height);
      render = pdfPage.render({ canvas: surface, viewport, annotationMode: AnnotationMode.DISABLE });
      return render.promise;
    }).catch(() => { if (alive) setProblem('This page could not be rendered.'); });
    return () => { alive = false; render?.cancel(); };
  }, [doc, page, zoom]);
  return (
    <div className="practice-pdf">
      <div className="practice-row">
        <Button disabled={page <= 1 || !doc} onClick={() => setPage(n => n - 1)}>Previous</Button>
        <span>{doc ? `Page ${page} of ${doc.numPages}` : 'Opening PDF…'}</span>
        <Button disabled={!doc || page >= doc.numPages} onClick={() => setPage(n => n + 1)}>Next</Button>
        <label>Zoom <select value={zoom} onChange={e => setZoom(Number(e.currentTarget.value))}><option value={0.75}>75%</option><option value={1}>100%</option><option value={1.5}>150%</option><option value={2}>200%</option></select></label>
      </div>
      {problem && <p role="alert" className="problem">{problem}</p>}
      <div className="practice-paper"><canvas ref={canvas} aria-label={`PDF page ${page}`} hidden={!doc || !!problem}/></div>
      <p className="hint">Read only. PDF pages are not converted into notes or sent anywhere.</p>
    </div>
  );
}
