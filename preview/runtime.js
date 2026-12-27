// Load unchanged compiled React modules from the pinned JupyterLab distribution.
// The alias is JupyterLab's federated React import. No React behavior is replaced.
const factories = Object.assign({}, ...globalThis.webpackChunk_jupyterlab_application_top.map((chunk) => chunk[1]));
const cache = new Map();
function requireModule(id) {
  if (id === 44914) id = 96540;
  if (cache.has(id)) return cache.get(id).exports;
  if (!factories[id]) throw new Error(`Missing pinned runtime module ${id}`);
  const module = { exports: {} };
  cache.set(id, module);
  factories[id](module, module.exports, requireModule);
  return module.exports;
}
export const React = requireModule(96540);
export const ReactDOM = requireModule(40961);
