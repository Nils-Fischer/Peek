'use strict';
// CommonJS module: a tiny static file server with caching headers.
const http = require('node:http');
const fs = require('node:fs/promises');
const path = require('node:path');

const ROOT = path.resolve(process.argv[2] ?? '.');
const TYPES = { '.html': 'text/html', '.css': 'text/css', '.js': 'text/javascript', '.png': 'image/png' };

async function serve(req, res) {
  const url = new URL(req.url, `http://${req.headers.host}`);
  const file = path.join(ROOT, decodeURIComponent(url.pathname));
  if (!file.startsWith(ROOT)) {
    res.writeHead(403).end('Forbidden');
    return;
  }
  try {
    const body = await fs.readFile(file);
    res.writeHead(200, {
      'Content-Type': TYPES[path.extname(file)] ?? 'application/octet-stream',
      'Cache-Control': 'max-age=3600',
    });
    res.end(body);
  } catch (err) {
    res.writeHead(err.code === 'ENOENT' ? 404 : 500).end(String(err.message));
  }
}

module.exports = { serve };
if (require.main === module) {
  http.createServer(serve).listen(8080, () => console.log(`Serving ${ROOT} on :8080`));
}

async function route({ url = '/' }) {
  if (/^\/healthz?$/.test(url)) return { ok: true };
}
