const assert = require('node:assert/strict')
const { fork } = require('node:child_process')
const { pathToFileURL } = require('node:url')
const fs = require('node:fs')
const { createProtocolConnection, IPCMessageReader, IPCMessageWriter } = require('vscode-languageserver/node')

async function run() {
  const child = fork('dist/server.js', ['--node-ipc'])
  const rpc = createProtocolConnection(new IPCMessageReader(child), new IPCMessageWriter(child))
  const timeout = setTimeout(() => { child.kill(); throw Error('LSP timeout') }, 15000)
  rpc.listen()
  try {
    await rpc.sendRequest('initialize', { processId: process.pid, rootUri: null, capabilities: {} })
    rpc.sendNotification('initialized', {})
    const uri = pathToFileURL('../../examples/modules/editor.parcel').href
    const textDocument = { uri }
    let version = 0
    function edit(text) {
      return new Promise(resolve => {
        const subscription = rpc.onNotification('textDocument/publishDiagnostics', result => {
          subscription.dispose()
          resolve(result.diagnostics)
        })
        if (!version) rpc.sendNotification('textDocument/didOpen', {
          textDocument: { uri, languageId: 'parcel', text, version: ++version }
        })
        else rpc.sendNotification('textDocument/didChange', {
          textDocument: { uri, version: ++version }, contentChanges: [{ text }]
        })
      })
    }
    for (const file of fs.readdirSync('../../examples').filter(f => f.endsWith('.parcel') && f !== 'package.parcel')) {
      assert.deepEqual(await edit(fs.readFileSync('../../examples/' + file, 'utf8')), [], file)
    }
    for (const text of ['--[ unclosed', '{', ']', '(', 'const = 2', '"{x"']) {
      assert.ok((await edit(text)).length, text)
    }
    const program = [
      '@bake(tools.arithmetic as calc)',
      '--- A counter',
      'pub struct Counter { value:int }',
      'impl Counter { declare bump(self:ref mut Self, n:int) {} }',
      'declare enum State { Ready }',
      'declare trait Show { declare show(ref self) }',
      'declare main() {',
      '  var c:Counter = Counter { value:0 }',
      '  c.bump(calc.add(1, 2))',
      '  const label = "😀 {c}" -- ( declare fake()',
      '}'
    ].join('\n')
    assert.deepEqual(await edit(program), [])
    const query = (method, line, character) => rpc.sendRequest('textDocument/' + method,
      { textDocument, position: { line, character } })
    const symbols = (await query('documentSymbol')).map(s => s.name)
    for (const name of ['Counter', 'impl Counter', 'State', 'Show', 'main', 'bump']) assert.ok(symbols.includes(name))
    assert.ok(!symbols.includes('fake'))
    const items = (await query('completion', 7, 2)).map(i => i.label)
    for (const label of ['pub struct', 'declare pub fn', 'impl', 'proof / incorrect', 'Option', 'u128', 'main']) {
      assert.ok(items.includes(label), label)
    }
    assert.ok((await query('completion', 0, 6)).some(i => i.label === 'std.io'))
    assert.match((await query('hover', 7, 9)).contents[1], /A counter/)
    assert.match((await query('hover', 2, 28)).contents, /i64/)
    assert.deepEqual((await query('definition', 7, 9)).map(d => d.range.start.line), [2, 3])
    assert.equal((await query('definition', 9, 21))[0].range.start.line, 7)
    assert.match((await query('definition', 8, 15))[0].uri, /tools\/arithmetic.parcel$/)
    assert.equal((await query('signatureHelp', 8, 21)).activeParameter, 1)
    assert.deepEqual((await query('signatureHelp', 8, 9)).signatures[0].parameters, [{ label: 'n:int' }])
    await edit('@bake(std.compile)\ndeclare main() {\n  compile.assert(true, "ok")\n}')
    const checks = await query('completion', 2, 10)
    assert.deepEqual(checks.map(i => i.label), ['prevent', 'assert'])
    assert.match((await query('hover', 2, 12)).contents[1], /constant boolean/)
    assert.equal((await query('signatureHelp', 2, 23)).activeParameter, 1)
    await edit('declare id(value:int):int { return value }')
    assert.equal((await query('definition', 0, 36))[0].range.start.character, 11)
    await rpc.sendRequest('shutdown')
    rpc.sendNotification('exit')
    console.log('Parcel LSP checks passed')
  } finally {
    clearTimeout(timeout)
    rpc.dispose()
    child.kill()
  }
}
run().catch(error => { console.error(error); process.exitCode = 1 })
