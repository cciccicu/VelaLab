// Preserve the JS runtime's full DOM separately. Text leaves on Vela may
// all have nodeId 0; they are not independently selectable CSS elements.
function collect(node, elements) {
  if (node.nodeType === 1) {
    const attributes = []
    const keys = node.attributes ?? []
    for (let i = 0; i < keys.length; i += 2) attributes.push([keys[i], keys[i + 1]])
    // 4.0 static labels may have neither an element value nor a value
    // attribute. Only collect direct text leaves, never nested controls.
    const leaves = (node.children ?? []).filter(child => child.nodeType === 3)
    const value = leaves.length && (node.nodeValue == null || node.nodeValue === '')
      ? leaves.map(child => child.nodeValue).join('')
      : node.nodeValue
    elements.push({
      id: node.nodeId, parent: node.parentId, name: node.localName || node.nodeName,
      value, attributes
    })
  }
  for (const child of node.children ?? []) collect(child, elements)
}

export async function components(inspector, options) {
  const connection = inspector.changes.cursor
  const { root } = await inspector.request('DOM.getDocument', { depth: -1 }, options)
  if (!root || root.nodeType !== 9) throw new Error('运行时未返回 JS 组件文档')
  const elements = []
  collect(root, elements)
  const after = inspector.events.cursor
  function checkDocument() {
    const { entries, missed } = inspector.events.read(after)
    if (connection !== inspector.changes.cursor || missed || entries.some(event =>
      event.method === 'DOM.documentUpdated' || event.method === 'Page.frameNavigated')) {
      throw new Error('页面已更新，请重新读取组件树')
    }
  }
  return {
    root, elements,
    async style(id, requestOptions) {
      if (!(id > 0) || !elements.some(element => element.id === id)) throw new Error('请选择此组件树中的元素')
      checkDocument()
      const result = await inspector.request('CSS.getComputedStyleForNode', { nodeId: id }, requestOptions)
      if (!Array.isArray(result?.computedStyle)) throw new Error('未返回 CSS 计算样式')
      // The same app can navigate and reuse the node id during a CDP request.
      checkDocument()
      // Keep duplicates in order. The runtime may return two height values.
      return result.computedStyle
    }
  }
}
