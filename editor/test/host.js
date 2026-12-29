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
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'bento-editor-'))
  const file = path.join(dir, 'main.b')
  try {
    fs.writeFileSync(file, '@bake(std.fmt)\ndeclare main() {\n    const n = 7\n    const label = fmt.format("{n} {}", missing)\n}')
    const doc = await vscode.workspace.openTextDocument(file)
    const editor = await vscode.window.showTextDocument(doc)
    assert.equal(doc.languageId, 'bento')
    const diagnostics = () => vscode.languages.getDiagnostics(doc.uri)
    await waitUntil(() => diagnostics().some(d => d.message.includes('missing')))
    const i = doc.getText().indexOf('missing')
    await editor.edit(edit => edit.replace(new vscode.Range(doc.positionAt(i), doc.positionAt(i+7)), 'n'))
    await waitUntil(() => !diagnostics().length)
    const query = (provider, part, delta) => vscode.commands.executeCommand(
      'vscode.execute' + provider + 'Provider', doc.uri, doc.positionAt(doc.getText().indexOf(part) + delta))
    const items = await query('CompletionItem', 'fmt.', 4)
    assert.ok(items.items.some(item => item.label === 'format'))
    assert.ok((await query('Hover', 'format', 2)).length)
    assert.ok((await query('Definition', '{n}', 1)).length)
    await vscode.commands.executeCommand('bento.restartServer')
    await waitUntil(async () => (await query('Hover', 'format', 2)).length > 0)
    await doc.save()
    console.log('Bento extension host checks passed')
  } finally {
    fs.rmSync(dir, { recursive: true, force: true })
  }
}
