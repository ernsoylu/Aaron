/**
 * Minimal static file server for the Aaron P0 Playwright tests.
 *
 * Serves files from the fixtures directory with correct MIME types,
 * including application/wasm for .wasm files.
 *
 * Usage: node tests/fixtures/serve.mjs [port]
 */

import http from 'http';
import fs from 'fs';
import path from 'path';
import { fileURLToPath } from 'url';

const __filename = fileURLToPath(import.meta.url);
const ROOT = path.dirname(__filename);
const PORT = parseInt(process.env.AARON_TEST_PORT ?? process.argv[2] ?? '3002', 10);

const MIME_TYPES = {
  '.html': 'text/html; charset=utf-8',
  '.js':   'text/javascript; charset=utf-8',
  '.mjs':  'text/javascript; charset=utf-8',
  '.wasm': 'application/wasm',
  '.json': 'application/json; charset=utf-8',
  '.css':  'text/css; charset=utf-8',
  '.map':  'application/json; charset=utf-8',
};

const server = http.createServer((req, res) => {
  // Strip query string.
  const urlPath = req.url.split('?')[0];
  let decoded;
  try {
    decoded = decodeURIComponent(urlPath === '/' ? '/index.html' : urlPath);
  } catch {
    res.writeHead(400);
    res.end('Bad request');
    return;
  }
  const filePath = path.resolve(ROOT, '.' + path.posix.normalize(decoded));

  // Security: serve only files inside ROOT (a sibling such as ROOT-evil/ fails too).
  if (!filePath.startsWith(ROOT + path.sep)) {
    res.writeHead(403);
    res.end('Forbidden');
    return;
  }

  fs.readFile(filePath, (err, data) => {
    if (err) {
      if (err.code === 'ENOENT') {
        res.writeHead(404, { 'Content-Type': 'text/plain' });
        res.end(`Not found: ${urlPath}`);
      } else {
        res.writeHead(500);
        res.end('Server error');
      }
      return;
    }

    const ext = path.extname(filePath).toLowerCase();
    const contentType = MIME_TYPES[ext] ?? 'application/octet-stream';

    res.writeHead(200, {
      'Content-Type': contentType,
      // Allow Wasm instantiation from workers without SharedArrayBuffer.
      // COOP/COEP are not required for the P0 baseline (design section 4).
      'Cache-Control': 'no-cache',
    });
    res.end(data);
  });
});

server.listen(PORT, '127.0.0.1', () => {
  // Write to stdout so Playwright can detect the server is ready.
  process.stdout.write(`Aaron test server listening on http://127.0.0.1:${PORT}\n`);
});

server.on('error', (err) => {
  process.stderr.write(`Server error: ${err.message}\n`);
  process.exit(1);
});
