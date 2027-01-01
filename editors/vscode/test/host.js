// Run with the VS Code CLI's --extensionTestsPath in a temporary profile.
const vscode = require('vscode')
const assert = require('node:assert/strict')
const path = require('node:path')
const fs = require('node:fs')
const os = require('node:os')

async function waitUntil(test) {
  for (let i = 0; i < 100; i++) {
    if (await test()) return
    await new Promise(resolve => setTimeout(resolve, 100))
  }
  throw new Error('Timed out waiting for ' + test)
}

exports.run = async () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'parcel-editor-'))
  const file = path.join(dir, 'main.parcel')
  try {
    fs.writeFileSync(file, 'declare format(value:int):int { return value }\ndeclare main() {\n    const n = 7\n    const label = format(n) ]\n    const s = "{n}"\n}')
    const doc = await vscode.workspace.openTextDocument(file)
    const editor = await vscode.window.showTextDocument(doc)
    assert.equal(doc.languageId, 'parcel')
    const diagnostics = () => vscode.languages.getDiagnostics(doc.uri)
    await waitUntil(() => diagnostics().some(d => d.message.includes(']')))
    const i = doc.getText().indexOf(']')
    await editor.edit(edit => edit.replace(new vscode.Range(doc.positionAt(i), doc.positionAt(i+1)), ''))
    await waitUntil(() => !diagnostics().length)
    const query = (provider, part, delta) => vscode.commands.executeCommand(
      'vscode.execute' + provider + 'Provider', doc.uri, doc.positionAt(doc.getText().indexOf(part) + delta))
    const items = await query('CompletionItem', 'format(n)', 2)
    assert.ok(items.items.some(item => item.label === 'format'))
    assert.ok((await query('Hover', 'format', 2)).length)
    assert.ok((await query('Definition', '{n}', 1)).length)
    const help = await query('SignatureHelp', 'format(n)', 7)
    assert.equal(help.signatures[0].parameters[0].label, 'value:int')
    await vscode.commands.executeCommand('parcel.restartServer')
    await waitUntil(async () => (await query('Hover', 'format', 2)).length > 0)
    await doc.save()
    console.log('Parcel extension host checks passed')
  } finally {
    fs.rmSync(dir, { recursive: true, force: true })
  }
}
