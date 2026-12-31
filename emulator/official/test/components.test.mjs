import assert from 'node:assert/strict'
import test from 'node:test'
import { components } from '../inspector/components.mjs'
import { Events } from '../events.mjs'

test('a JS component keeps its id, text leaves do not collide and CSS preserves duplicate names', async () => {
  const labels = ['Count', '42'].map((value, i) => ({
    nodeId: i + 2, nodeType: 1, parentId: 1, nodeName: 'text', nodeValue: value,
    attributes: ['class', 'counter'], children: [{ nodeType: 3, nodeId: 0, nodeValue: value }]
  }))
  const root = { nodeType: 9, nodeId: 1, children: labels }
  const computedStyle = [{ name: 'height', value: '30px' }, { name: 'height', value: '21px' }]
  const inspector = {
    changes: new Events(4), events: new Events(4),
    async request(method, params) {
      if (method === 'DOM.getDocument') return { root }
      assert.equal(method, 'CSS.getComputedStyleForNode')
      assert.equal(params.nodeId, 2)
      return { computedStyle }
    }
  }
  const tree = await components(inspector)
  assert.equal(tree.root, root)
  assert.deepEqual(tree.elements.map(e => e.id), [2, 3])
  assert.deepEqual(tree.elements[0].attributes, [['class', 'counter']])
  assert.deepEqual(await tree.style(2), computedStyle)
  await assert.rejects(tree.style(0), /元素/)
  inspector.events.append({ method: 'DOM.documentUpdated' })
  await assert.rejects(tree.style(2), /更新/)
  const second = await components(inspector)
  inspector.changes.append({ ready: false })
  await assert.rejects(second.style(2), /更新/)
})

test('PRE static labels can have only anonymous text children without an element value', async () => {
  const label = {
    nodeType: 1, nodeId: 126, nodeName: 'text', nodeValue: '',
    children: [{ nodeType: 3, nodeId: 0, nodeValue: 'Exit' }]
  }
  const root = { nodeType: 9, children: [{ nodeType: 1, nodeId: 127, nodeValue: '', children: [label] }] }
  const tree = await components({
    changes: new Events(4), events: new Events(4),
    async request() { return { root } }
  })
  assert.deepEqual(tree.elements.map(e => [e.id, e.value]), [[127, ''], [126, 'Exit']])
  assert.equal(label.nodeValue, '')
  assert.deepEqual(tree.elements[1].attributes, [])
})

test('navigation during a CSS request invalidates the result even if the node id is reused', async () => {
  const root = { nodeType: 9, children: [{ nodeType: 1, nodeId: 7, nodeName: 'text' }] }
  const result = Promise.withResolvers()
  let requests = 0
  const inspector = {
    changes: new Events(4), events: new Events(4),
    async request(method) {
      if (method === 'DOM.getDocument') return { root }
      requests++
      return result.promise
    }
  }
  const tree = await components(inspector)
  const pending = tree.style(7)
  inspector.events.append({ method: 'Page.frameNavigated' })
  result.resolve({ computedStyle: [{ name: 'color', value: 'red' }] })
  await assert.rejects(pending, /页面已更新/)
  await assert.rejects(tree.style(7), /页面已更新/)
  assert.equal(requests, 1)
  const next = await components(inspector)
  assert.equal((await next.style(7))[0].value, 'red')
})
