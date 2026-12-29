const fs = require('node:fs')
const path = require('node:path')

require('esbuild').buildSync({
  entryPoints: ['extension.js'],
  bundle: true,
  platform: 'node',
  target: 'node18',
  external: ['vscode'],
  outfile: 'dist/extension.js'
})

// Retain the notices for bundled runtime dependencies in the VSIX.
const licenses = []
for (const [dir, pkg] of Object.entries(require('./package-lock.json').packages)) {
  if (!dir || pkg.dev) continue
  const file = fs.readdirSync(dir).find(name => /^license(\.|$)/i.test(name))
  licenses.push(path.basename(dir) + ' ' + pkg.version, fs.readFileSync(path.join(dir, file), 'utf8'))
}
fs.writeFileSync('dist/THIRD-PARTY.txt', licenses.join('\n\n'))
fs.copyFileSync('../LICENSE', 'LICENSE')
