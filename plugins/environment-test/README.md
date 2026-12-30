# environment-test

A small plugin that reads the weather `sea:env` the two ways another mod can: the shared block, twice a second, and the
message. Its overlay page says first whether a weather engine is active or mods use their own constants, then shows both.
It changes nothing in the game. Use it to check that an engine such as [`weather-engine`](../weather-engine/README.md)
publishes, or as a start for your own reader. It needs Sea 0.25.0.

Build it (see [PLUGINS](../../docs/PLUGINS.md#build-and-enable)), copy `environment_test.dll` to `sea/mods/environment-test/plugin.dll`
and add `"native:environment-test"` to `mods` in `sea/sea.toml`, next to `"native:weather-engine"`.
