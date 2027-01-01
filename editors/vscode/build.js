const fs = require('node:fs')
const path = require('node:path')

const esbuild = require('esbuild')
const options = {
  entryPoints: ['client/src/extension.ts', 'server/src/server.ts'],
  bundle: true,
  platform: 'node',
  target: 'node18',
  external: ['vscode'],
  outdir: 'dist', entryNames: '[name]', sourcemap: true
}
if (process.argv.includes('--watch')) esbuild.context(options).then(ctx => ctx.watch())
else esbuild.buildSync(options)

// Retain the notices for bundled runtime dependencies in the VSIX.
fs.mkdirSync('dist', { recursive: true })
const licenses = []
for (const [dir, pkg] of Object.entries(require('./package-lock.json').packages)) {
  if (!dir.includes('node_modules/') || pkg.dev || pkg.link) continue
  const file = fs.readdirSync(dir).find(name => /^license(\.|$)/i.test(name))
  licenses.push(path.basename(dir) + ' ' + pkg.version, fs.readFileSync(path.join(dir, file), 'utf8'))
}
fs.writeFileSync('dist/THIRD-PARTY.txt', licenses.join('\n\n'))
fs.copyFileSync('../../LICENSE', 'LICENSE')
