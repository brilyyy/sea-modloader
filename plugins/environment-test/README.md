# environment-test

A small plugin that reads [`environment`](../environment/README.md) the two ways another mod can: the shared block
`environment:env`, twice a second, and the message `environment:env`. It shows both on its overlay page and changes nothing
in the game. Use it to check that `environment` publishes, or as a start for your own reader.

Build it (see [PLUGINS](../../docs/PLUGINS.md#build-and-enable)), copy `environment_test.dll` to `sea/mods/environment-test/plugin.dll`
and add `"native:environment-test"` to `mods` in `sea/sea.toml`, next to `"native:environment"`.
