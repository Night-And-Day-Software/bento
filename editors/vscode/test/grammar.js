const assert = require('node:assert/strict')
const fs = require('node:fs')
const tm = require('vscode-textmate')
const onig = require('vscode-oniguruma')

async function test() {
  const wasm = fs.readFileSync(require.resolve('vscode-oniguruma/release/onig.wasm'))
  await onig.loadWASM(wasm.buffer.slice(wasm.byteOffset, wasm.byteOffset + wasm.byteLength))
  const registry = new tm.Registry({
    onigLib: Promise.resolve(onig),
    loadGrammar: async scope => scope === 'source.parcel-manifest'
      ? require('../syntaxes/parcel-manifest.tmLanguage.json')
      : require('../syntaxes/parcel.tmLanguage.json')
  })
  const grammar = await registry.loadGrammar('source.parcel')
  const line = 'const x = "{{sum}} = {item.n + 1:04X}" -- {ignored}'
  const { tokens } = grammar.tokenizeLine(line, tm.INITIAL)
  function scope(part) {
    const i = line.indexOf(part)
    return tokens.find(t => t.startIndex <= i && i < t.endIndex).scopes.at(-1)
  }
  assert.equal(scope('{{'), 'constant.character.escape.parcel')
  assert.equal(scope('item'), 'variable.other.parcel')
  assert.equal(scope(':04X'), 'constant.other.format.parcel')
  assert.equal(scope('ignored'), 'comment.line.double-dash.parcel')
  const state = grammar.tokenizeLine('--[ comment', tm.INITIAL).ruleStack
  assert.equal(grammar.tokenizeLine('declare ]--', state).tokens[0].scopes.at(-1), 'comment.block.parcel')
  const language = require('../package.json').contributes.languages
    .find(l => l.filenames?.includes('package.parcel'))
  assert.equal(language.id, 'parcel-manifest')
  const manifest = await registry.loadGrammar('source.parcel-manifest')
  assert.equal(manifest.tokenizeLine('package "hello" {', tm.INITIAL).tokens[0].scopes.at(-1),
    'keyword.control.parcel-manifest')
  require('../language-configuration.json')
  require('../snippets/parcel.json')
  console.log('Parcel grammar checks passed')
}
test().catch(error => { console.error(error); process.exitCode = 1 })
