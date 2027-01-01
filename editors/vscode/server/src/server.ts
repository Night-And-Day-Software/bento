import {
  createConnection, TextDocuments, TextDocumentSyncKind, CompletionItemKind as Item,
  InsertTextFormat, SymbolKind, Location, TextDocumentPositionParams, TextEdit
} from 'vscode-languageserver/node'
import { TextDocument } from 'vscode-languageserver-textdocument'
import { readFile, stat } from 'node:fs/promises'
import { dirname, resolve } from 'node:path'
import { fileURLToPath, pathToFileURL } from 'node:url'
import { analyze } from './document'
import { keywords, types, snippets, modules, nativeModules } from './catalog'

const connection = createConnection()
const documents = new TextDocuments(TextDocument)
type Index = ReturnType<typeof analyze>
const descriptions = new Map(Object.entries({ ...keywords, ...types }))
const indexes = new Map<string, Index>()
connection.onInitialize(() => ({
  capabilities: {
    textDocumentSync: TextDocumentSyncKind.Incremental,
    completionProvider: { triggerCharacters: ['@', '.', '('] },
    hoverProvider: true, definitionProvider: true, documentSymbolProvider: true,
    signatureHelpProvider: { triggerCharacters: ['(', ','] }
  }
}))

documents.onDidChangeContent(({ document }) => {
  const index = analyze(document)
  indexes.set(document.uri, index)
  connection.sendDiagnostics({ uri: document.uri, version: document.version, diagnostics: index.diagnostics })
})
documents.onDidClose(({ document }) => {
  indexes.delete(document.uri)
  connection.sendDiagnostics({ uri: document.uri, diagnostics: [] })
})

function context(p: TextDocumentPositionParams) {
  const index = indexes.get(p.textDocument.uri)!
  const at = index.doc.offsetAt(p.position)
  const before = index.code.slice(0, at)
  const start = at - (before.match(/@?\w*$/)![0].length)
  const name = index.code.slice(start).match(/^@?\w*/)![0]
  const receiver = index.code.slice(0, start).match(/(\w+)\.$/)?.[1]
  return { index, at, before, start, name, receiver }
}

// Read a single explicitly imported file on demand. Prefer unsaved open buffers.
async function imported(index: Index, receiver?: string) {
  if (!receiver) return
  const directive = /@bake\(\s*(?:"([^"\n]+\.parcel)"|([\w.]+))(?:\s+as\s+(\w+))?\s*\)/g
  for (const m of index.text.matchAll(directive)) {
    if (!index.code.startsWith('@bake', m.index)) continue
    const file = m[1] || m[2].replace(/^local\./, '').replaceAll('.', '/') + '.parcel'
    const base = file.split('/').pop()!
    // package.parcel is the package manifest, never a module.
    if (base === 'package.parcel' || (m[3] || base.slice(0, -'.parcel'.length)) !== receiver) continue
    if (m[2]?.startsWith('std.')) {
      const stub = nativeModules.get(m[2])
      return stub ? analyze(TextDocument.create('parcel:' + m[2], 'parcel', 0, stub)) : undefined
    }
    if (!index.doc.uri.startsWith('file:') || m[2]?.startsWith('pkg.')) return
    try {
      const path = resolve(dirname(fileURLToPath(index.doc.uri)), file)
      const uri = pathToFileURL(path).href
      if (indexes.has(uri)) return indexes.get(uri)
      const info = await stat(path)
      if (!info.isFile() || info.size > 2_000_000) return
      return analyze(TextDocument.create(uri, 'parcel', 0, await readFile(path, 'utf8')))
    } catch { return } // The import can be incomplete while typing.
  }
}

function visible(index: Index, at: number) {
  return index.entries.filter(e => !e.owner || e.kind === SymbolKind.Method ||
    (e.start <= at && e.owner.start <= at && at <= e.owner.end))
}
async function lookup(index: Index, at: number, name: string, receiver?: string) {
  const source = await imported(index, receiver)
  const entries = source ? source.entries.filter(e => !e.owner && /\bpub\b/.test(e.signature)) : visible(index, at)
  const matches = entries.filter(e => e.name === name)
  const binding = entries.find(e => e.name === receiver && e.owner)
  const target = binding?.signature.match(/[:=]\s*(\w+)/)?.[1] || receiver
  const entry = matches.find(e => e.owner?.name === target && target) ??
    matches.filter(e => e.kind === SymbolKind.Variable || e.kind === SymbolKind.Constant).at(-1) ??
    matches.find(e => e.kind !== SymbolKind.Namespace) ?? matches[0]
  if (entry) return { source: source || index, entry }
}

connection.onCompletion(async p => {
  const { index, before, at, receiver, start } = context(p)
  const bake = before.match(/@bake\(\s*([\w.]*)$/)
  if (bake) return modules.map(label => ({
    label, kind: Item.Module, textEdit: TextEdit.replace(index.range(at - bake[1].length, at), label)
  }))
  const source = await imported(index, receiver)
  const entries = source ? source.entries.filter(e => !e.owner && /\bpub\b/.test(e.signature)) : visible(index, at)
  const symbols = entries.map(e => ({
    label: e.name, detail: e.signature, documentation: e.docs,
    kind: e.params ? Item.Function : e.kind === SymbolKind.Struct ? Item.Struct : Item.Variable
  }))
  if (source) return symbols
  const words = (items: Record<string, string>, kind: Item) =>
    Object.entries(items).map(([label, documentation]) => ({ label, documentation, kind }))
  if (before.slice(start).startsWith('@')) return [{
    label: '@bake', kind: Item.Keyword, textEdit: TextEdit.replace(index.range(start, at), '@bake')
  }]
  return [
    ...symbols, ...words(keywords, Item.Keyword), ...words(types, Item.Class),
    ...Object.entries(snippets).map(([label, insertText]) => ({
      label, insertText, kind: Item.Snippet, insertTextFormat: InsertTextFormat.Snippet
    }))
  ]
})

connection.onHover(async p => {
  const { index, at, name, receiver } = context(p)
  const found = await lookup(index, at, name, receiver)
  if (found) return { contents: [{ language: 'parcel', value: found.entry.signature }, found.entry.docs] }
  const description = descriptions.get(name)
  return description ? { contents: description } : null
})

connection.onDefinition(async p => {
  const { index, at, name, receiver } = context(p)
  const found = await lookup(index, at, name, receiver)
  if (!found) return null
  const { source, entry } = found
  if (source.doc.uri.startsWith('parcel:')) return null
  const targets = [entry]
  if (entry.kind === SymbolKind.Struct || entry.kind === SymbolKind.Class || entry.kind === SymbolKind.Interface) {
    targets.push(...source.entries.filter(e => e.kind === SymbolKind.Namespace &&
      (e.name === name || e.signature.endsWith('for ' + name))))
  }
  return targets.map(e => Location.create(source.doc.uri, source.range(e.start, e.start + e.name.length)))
})

connection.onDocumentSymbol(({ textDocument }) => {
  const index = indexes.get(textDocument.uri)!
  return index.entries.map(e => ({
    name: e.kind === SymbolKind.Namespace ? e.signature : e.name,
    kind: e.kind, containerName: e.owner?.name,
    location: Location.create(textDocument.uri, index.range(e.start, e.end + 1))
  }))
})

connection.onSignatureHelp(async p => {
  const { index, at, before } = context(p)
  // Walk past nested arguments to find the innermost unfinished call.
  let depth = 0, argument = 0
  for (let i = at - 1; i >= 0; i--) {
    const c = before[i]
    if (')]}'.includes(c)) depth++
    if ('([{'.includes(c)) {
      if (depth) { depth--; continue }
      if (c !== '(') return null
      const call = before.slice(0, i).match(/(?:(\w+)\.)?(\w+)(?:<[^(){}]*>)?\s*$/)
      if (!call) return null
      const found = await lookup(index, at, call[2], call[1])
      if (!found?.entry.params) return null
      const { signature, docs, params } = found.entry
      return {
        signatures: [{ label: signature, documentation: docs, parameters: params.map(label => ({ label })) }],
        activeSignature: 0, activeParameter: Math.min(argument, Math.max(0, params.length - 1))
      }
    }
    if (!depth && c === ',') argument++
  }
  return null
})

documents.listen(connection)
connection.listen()
