import {useCallback, useEffect, useRef, useState} from 'react';
import {A2uiSurface, MarkdownComponentContext, type ReactCatalogComponent} from '@a2ui/react';
import {MessageProcessor, type ProcessableMessage, type SurfaceModel} from '@a2ui/web_core';
import {basicCatalog} from '@a2ui/web_core/catalogs/basic/v1';
import {RichMarkdown} from './RichMarkdown';

type LogEntry = {
  id: number;
  direction: 'in' | 'out' | 'error';
  time: string;
  payload: unknown;
};

type RawA2uiMessage = Record<string, unknown> & {
  createSurface?: {surfaceId?: string};
};

export default function App() {
  const [connected, setConnected] = useState(false);
  const [showInspector, setShowInspector] = useState(false);
  const [logs, setLogs] = useState<LogEntry[]>([]);
  const logSeqRef = useRef(0);

  const appendLog = useCallback((direction: LogEntry['direction'], payload: unknown) => {
    const entry: LogEntry = {
      id: ++logSeqRef.current,
      direction,
      time: new Date().toLocaleTimeString(),
      payload,
    };
    setLogs(prev => [entry, ...prev].slice(0, 60));
  }, []);

  const applyBatchRef = useRef<(messages: unknown[]) => void>(() => {});

  const [processor] = useState(() => {
    const p = new MessageProcessor<ReactCatalogComponent>(
      [basicCatalog],
      async action => {
        const envelope = {version: '1.0', action};
        appendLog('out', envelope);
        try {
          const res = await fetch('/api/a2ui/action', {
            method: 'POST',
            headers: {'Content-Type': 'application/json'},
            body: JSON.stringify(envelope),
          });
          if (!res.ok) {
            appendLog('error', {status: res.status, text: await res.text()});
            return;
          }
          const data = (await res.json()) as {messages?: unknown[]};
          if (Array.isArray(data.messages)) {
            applyBatchRef.current(data.messages);
          }
        } catch (err) {
          appendLog('error', String(err));
        }
      },
      {version: '1.0'},
    );
    return p;
  });

  const applyBatch = useCallback(
    (messages: unknown[]) => {
      if (!Array.isArray(messages) || messages.length === 0) return;

      // Ensure SSE reconnects or repeated template deliveries are idempotent:
      // if createSurface targets a surfaceId already active in MessageProcessor, delete it first.
      const normalized: ProcessableMessage[] = [];
      for (const raw of messages) {
        const msg = raw as RawA2uiMessage;
        const sid = msg?.createSurface?.surfaceId;
        if (sid && processor.getSurface(sid)) {
          normalized.push({version: '1.0', deleteSurface: {surfaceId: sid}} as ProcessableMessage);
        }
        normalized.push(raw as ProcessableMessage);
      }

      const errors = processor.processMessagesWithErrors(normalized);
      appendLog('in', messages);
      if (errors.length > 0) {
        appendLog('error', errors);
        console.error('[A2UI validation errors]', errors);
      }
    },
    [appendLog, processor],
  );

  applyBatchRef.current = applyBatch;

  const [surfaces, setSurfaces] = useState<SurfaceModel<ReactCatalogComponent>[]>(() =>
    Array.from(processor.getSurfaces().values()),
  );

  useEffect(() => {
    const sync = () => setSurfaces(Array.from(processor.getSurfaces().values()));
    const createdSub = processor.onSurfaceCreated(sync);
    const deletedSub = processor.onSurfaceDeleted(sync);
    return () => {
      createdSub.unsubscribe();
      deletedSub.unsubscribe();
    };
  }, [processor]);

  useEffect(() => {
    const es = new EventSource('/api/a2ui/events');
    es.onopen = () => setConnected(true);
    es.onerror = () => setConnected(false);
    es.addEventListener('a2ui', (evt: MessageEvent<string>) => {
      try {
        const parsed = JSON.parse(evt.data);
        if (Array.isArray(parsed)) {
          applyBatch(parsed);
        }
      } catch (err) {
        appendLog('error', `Failed to parse SSE payload: ${String(err)}`);
      }
    });
    return () => {
      es.close();
      setConnected(false);
    };
  }, [appendLog, applyBatch]);

  const boardSurface = surfaces.find(s => s.id === 'todo_board');
  const detailSurface = surfaces.find(s => s.id === 'ticket_detail');
  const composerSurface = surfaces.find(s => s.id === 'todo_composer');
  const otherSurfaces = surfaces.filter(
    s => s.id !== 'todo_board' && s.id !== 'ticket_detail' && s.id !== 'todo_composer',
  );

  return (
    <MarkdownComponentContext.Provider value={RichMarkdown}>
      <div className="host-shell">
      <header className="host-bar">
        <div className="host-brand">
          <span className={`status-dot ${connected ? 'ok' : 'off'}`} />
          <strong>TDWA</strong>
          <span className="host-sub">ToDo With Agent · A2UI v1.0 Basic Catalog · Live SQLite Sync</span>
        </div>
        <button
          type="button"
          className="inspector-toggle"
          onClick={() => setShowInspector(v => !v)}
        >
          {showInspector ? 'Hide A2UI Protocol Log' : `A2UI Protocol Log (${logs.length})`}
        </button>
      </header>

      <main className="host-grid">
        <section className="surface-primary">
          {boardSurface ? (
            <A2uiSurface surface={boardSurface} />
          ) : (
            <div className="empty-state">Waiting for A2UI surfaces from TDWA server...</div>
          )}
          {otherSurfaces.map(surface => (
            <A2uiSurface key={surface.id} surface={surface} />
          ))}
        </section>

        <aside className="surface-side">
          {detailSurface && (
            <div className="surface-slot">
              <A2uiSurface surface={detailSurface} />
            </div>
          )}
          {composerSurface && (
            <div className="surface-slot">
              <A2uiSurface surface={composerSurface} />
            </div>
          )}
        </aside>
      </main>

      {showInspector && (
        <section className="inspector-panel">
          <div className="inspector-head">
            <strong>A2UI v1.0 Wire Messages</strong>
            <button type="button" onClick={() => setLogs([])}>
              Clear
            </button>
          </div>
          <div className="inspector-list">
            {logs.map(entry => (
              <details key={entry.id} className={`log-item log-${entry.direction}`}>
                <summary>
                  <span>[{entry.time}]</span>{' '}
                  <strong>{entry.direction.toUpperCase()}</strong>
                </summary>
                <pre>{JSON.stringify(entry.payload, null, 2)}</pre>
              </details>
            ))}
          </div>
        </section>
      )}
      </div>
    </MarkdownComponentContext.Provider>
  );
}
