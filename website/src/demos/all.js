// The demos of the start page, in the order of the page. `benchmark` is what content/benchmark.ts reads from BENCHMARK.md.
import agent from './agent.js'
import files from './files.js'
import rules from './rules.js'
import events from './events.js'
import limits from './limits.js'
import plugins from './plugins.js'
import bench from './bench.js'
export default (benchmark) => [agent, files, rules, events, limits, plugins, bench(benchmark)]
