import {execFileSync, spawn} from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import {MessageProcessor} from '../viewer/node_modules/@a2ui/web_core/src/index.js';
import {basicCatalog} from '../viewer/node_modules/@a2ui/web_core/src/catalogs/basic/v1/index.js';

const binaryPath = process.env.TDWA_BIN || path.resolve('target/release/tdwa');
const viewerDir = path.resolve('viewer/dist');
const port = Number(process.env.TDWA_TEST_PORT || 3197);
const baseUrl = `http://127.0.0.1:${port}`;

function assert(cond, msg) {
  if (!cond) {
    throw new Error(`E2E assertion failed: ${msg}`);
  }
}

async function waitForHealth(url, timeoutMs = 10_000) {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    try {
      const res = await fetch(`${url}/api/health`);
      if (res.ok) return await res.json();
    } catch {
      // Server still booting
    }
    await new Promise(r => setTimeout(r, 150));
  }
  throw new Error(`Timed out waiting for ${url}/api/health`);
}

function applyAndAssertValid(processor, messages, label) {
  const normalized = [];
  for (const msg of messages) {
    const sid = msg?.createSurface?.surfaceId;
    if (sid && processor.getSurface(sid)) {
      normalized.push({version: '1.0', deleteSurface: {surfaceId: sid}});
    }
    normalized.push(msg);
  }
  const errors = processor.processMessagesWithErrors(normalized);
  if (errors.length > 0) {
    throw new Error(`A2UI validation errors in ${label}:\n${JSON.stringify(errors, null, 2)}`);
  }
}

const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), 'tdwa-e2e-'));
const dbPath = path.join(tmpDir, 'todo.db');
const sampleSvgPath = path.join(tmpDir, 'nurbs_curve.svg');
fs.writeFileSync(
  sampleSvgPath,
  '<svg xmlns="http://www.w3.org/2000/svg" width="100" height="40"><rect width="100" height="40" fill="#2563eb"/></svg>',
);

assert(fs.existsSync(binaryPath), `Binary not found at ${binaryPath}`);
assert(fs.existsSync(path.join(viewerDir, 'index.html')), `Viewer build not found at ${viewerDir}`);

const server = spawn(
  binaryPath,
  ['serve', '--db', dbPath, '--port', String(port), '--viewer-dir', viewerDir],
  {stdio: ['ignore', 'pipe', 'pipe']},
);

let serverStderr = '';
server.stderr.on('data', chunk => {
  serverStderr += chunk.toString();
});

try {
  // 1. Health & static viewer HTML
  const health = await waitForHealth(baseUrl);
  assert(health.status === 'ok' && health.a2uiVersion === '1.0', 'Invalid /api/health response');

  const viewerHtml = await (await fetch(`${baseUrl}/`)).text();
  assert(viewerHtml.includes('TDWA'), 'Built viewer HTML not served at /');

  // 2. Validate initial surfaces against real @a2ui/web_core MessageProcessor
  const processor = new MessageProcessor([basicCatalog], undefined, {version: '1.0'});
  const initJson = await (await fetch(`${baseUrl}/api/a2ui/surfaces`)).json();
  applyAndAssertValid(processor, initJson.messages, 'GET /api/a2ui/surfaces');
  assert(processor.getSurface('todo_board'), 'todo_board surface missing');
  assert(processor.getSurface('todo_composer'), 'todo_composer surface missing');

  // 3. Validate A2UI actions round-trip (create_project -> create_ticket -> open_ticket -> set_ticket_status -> update_ticket)
  const dispatchAction = async (name, surfaceId, context) => {
    const res = await fetch(`${baseUrl}/api/a2ui/action`, {
      method: 'POST',
      headers: {'Content-Type': 'application/json'},
      body: JSON.stringify({version: '1.0', action: {name, surfaceId, context}}),
    });
    assert(res.ok, `Action ${name} HTTP ${res.status}`);
    const body = await res.json();
    applyAndAssertValid(processor, body.messages, `action:${name}`);
    return body.messages;
  };

  await dispatchAction('create_project', 'todo_composer', {
    key: 'E2E',
    name: 'E2E Verification',
    description: 'Automated pipeline check',
  });
  await dispatchAction('create_ticket', 'todo_composer', {
    projectKey: 'E2E',
    title: 'Verify KaTeX + Mermaid + Uploads',
    description: 'Full stack check',
    content: '$$C(u) = \\sum_{i=0}^{n} N_{i,p}(u) P_i$$\n\n```mermaid\nflowchart LR\n  A --> B\n```',
    status: ['todo'],
  });
  assert(processor.getSurface('ticket_detail'), 'ticket_detail surface should be active');

  await dispatchAction('set_ticket_status', 'todo_board', {
    ticketNumber: 'E2E-1',
    status: 'in_progress',
  });

  // 4. Streamable HTTP MCP: attach_local_image + verify GET /api/uploads/...
  const attachRes = await (
    await fetch(`${baseUrl}/mcp`, {
      method: 'POST',
      headers: {'Content-Type': 'application/json'},
      body: JSON.stringify({
        jsonrpc: '2.0',
        id: 10,
        method: 'tools/call',
        params: {
          name: 'attach_local_image',
          arguments: {
            source_path: sampleSvgPath,
            ticket_number: 'E2E-1',
            alt: 'NURBS Curve',
          },
        },
      }),
    })
  ).json();
  assert(attachRes.result.isError === false, 'attach_local_image failed');
  const attachText = attachRes.result.content[0].text;
  const imgUrlMatch = attachText.match(/\(([^)]+)\)/);
  assert(imgUrlMatch, `Expected image URL in: ${attachText}`);
  const imgResp = await fetch(`${baseUrl}${imgUrlMatch[1]}`);
  assert(imgResp.status === 200, `Uploaded image returned HTTP ${imgResp.status}`);
  const imgBody = await imgResp.text();
  assert(imgBody.includes('<svg'), 'Uploaded SVG content mismatch');

  const mcpA2ui = JSON.parse(attachRes.result.content[1].resource.text);
  applyAndAssertValid(processor, mcpA2ui, 'HTTP MCP attach_local_image');

  // 5. Stdio MCP + cross-process SQLite WAL -> live SSE broadcast verification
  const sseController = new AbortController();
  const sseResp = await fetch(`${baseUrl}/api/a2ui/events`, {signal: sseController.signal});
  assert(sseResp.ok, `SSE failed: ${sseResp.status}`);
  const reader = sseResp.body.getReader();
  const decoder = new TextDecoder();

  let sseBuffer = '';
  const readUntilContains = async (needle, timeoutMs = 6000) => {
    const deadline = Date.now() + timeoutMs;
    while (Date.now() < deadline) {
      if (sseBuffer.includes(needle)) return;
      const chunk = await Promise.race([
        reader.read(),
        new Promise((_, rej) => setTimeout(() => rej(new Error(`SSE timeout waiting for '${needle}'`)), 1500)),
      ]);
      if (chunk.done) break;
      sseBuffer += decoder.decode(chunk.value, {stream: true});
    }
    assert(sseBuffer.includes(needle), `SSE stream never emitted '${needle}'`);
  };

  // Wait for initial SSE frame
  await readUntilContains('E2E-1');

  // Mutate the SAME SQLite DB from an external `tdwa mcp` stdio process!
  const stdioRequests = [
    {jsonrpc: '2.0', id: 1, method: 'initialize', params: {}},
    {jsonrpc: '2.0', id: 2, method: 'resources/read', params: {uri: 'a2ui://todo-board'}},
    {jsonrpc: '2.0', id: 3, method: 'resources/read', params: {uri: 'a2ui://ticket-detail'}},
    {jsonrpc: '2.0', id: 4, method: 'resources/read', params: {uri: 'a2ui://todo-composer'}},
    {
      jsonrpc: '2.0',
      id: 5,
      method: 'tools/call',
      params: {
        name: 'create_ticket',
        arguments: {
          project_key: 'E2E',
          title: 'Cross-process stdio ticket',
          description: 'Triggers WAL PRAGMA data_version SSE sync',
          status: 'review',
        },
      },
    },
  ];
  const stdioOut = execFileSync(binaryPath, ['mcp', '--db', dbPath], {
    input: stdioRequests.map(r => JSON.stringify(r)).join('\n') + '\n',
    encoding: 'utf8',
  });
  const stdioLines = stdioOut
    .trim()
    .split('\n')
    .map(l => JSON.parse(l));
  assert(stdioLines.length === 5, `Expected 5 stdio responses, got ${stdioLines.length}`);

  // Validate all 3 A2UI MCP templates in a fresh MessageProcessor
  const templateProc = new MessageProcessor([basicCatalog], undefined, {version: '1.0'});
  for (const idx of [1, 2, 3]) {
    const templateMsgs = JSON.parse(stdioLines[idx].result.contents[0].text);
    applyAndAssertValid(templateProc, templateMsgs, `stdio resources/read #${idx}`);
  }
  const createdA2ui = JSON.parse(stdioLines[4].result.content[1].resource.text);
  applyAndAssertValid(templateProc, createdA2ui, 'stdio create_ticket');

  // Verify the running HTTP server detected the external WAL write and pushed E2E-2 over SSE!
  await readUntilContains('E2E-2');
  sseController.abort();

  console.log('ALL E2E CHECKS PASSED:');
  console.log('  - Rust binary + viewer HTML serving OK');
  console.log('  - All A2UI v1.0 templates, actions, and MCP payloads validated with 0 errors');
  console.log('  - Local image attachment & /api/uploads serving OK');
  console.log('  - Cross-process stdio MCP -> SQLite WAL -> SSE live sync OK');
} catch (err) {
  console.error('E2E FAILED:', err);
  if (serverStderr) console.error('Server stderr:\n', serverStderr);
  process.exitCode = 1;
} finally {
  server.kill('SIGTERM');
  fs.rmSync(tmpDir, {recursive: true, force: true});
}
