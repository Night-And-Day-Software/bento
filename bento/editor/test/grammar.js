const assert = require('node:assert/strict')
const fs = require('node:fs')
const tm = require('vscode-textmate')
const onig = require('vscode-oniguruma')

async function test() {
  const wasm = fs.readFileSync(require.resolve('vscode-oniguruma/release/onig.wasm'))
  await onig.loadWASM(wasm.buffer.slice(wasm.byteOffset, wasm.byteOffset + wasm.byteLength))
  const registry = new tm.Registry({
    onigLib: Promise.resolve(onig),
    loadGrammar: async () => require('../syntaxes/bento.tmLanguage.json')
  })
  const grammar = await registry.loadGrammar('source.bento')
  const line = 'const x = "{{sum}} = {item.n + 1:04X}" -- {ignored}'
  const { tokens } = grammar.tokenizeLine(line, tm.INITIAL)
  function scope(part) {
    const i = line.indexOf(part)
    return tokens.find(t => t.startIndex <= i && i < t.endIndex).scopes.at(-1)
  }
  assert.equal(scope('{{'), 'constant.character.escape.bento')
  assert.equal(scope('item'), 'variable.other.bento')
  assert.equal(scope(':04X'), 'constant.other.format.bento')
  assert.equal(scope('ignored'), 'comment.line.double-dash.bento')
  const state = grammar.tokenizeLine('--[ comment', tm.INITIAL).ruleStack
  assert.equal(grammar.tokenizeLine('declare ]--', state).tokens[0].scopes.at(-1), 'comment.block.bento')
  require('../language-configuration.json')
  require('../snippets/bento.json')
  console.log('Bento grammar checks passed')
}
test().catch(error => { console.error(error); process.exitCode = 1 })
